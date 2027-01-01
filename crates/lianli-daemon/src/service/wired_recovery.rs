use super::open_workers::OpenWorkers;
use lianli_devices::registry::OpenedDevice;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

pub(super) const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
const ABSENCE_GRACE: Duration = Duration::from_secs(2);
const FAST_RETRIES: u32 = 18;
const SLOW_RETRY: Duration = Duration::from_secs(60);
const HEALTHY_PERIOD: Duration = Duration::from_secs(300);

#[derive(Default)]
pub(super) struct WiredRecovery {
    connections: HashMap<String, Connection>,
}

struct Connection {
    address: u8,
    absent_since: Option<Instant>,
    detached: bool,
    registered_at: Option<Instant>,
    attempts: u32,
    logged_phase: Option<RetryPhase>,
    state: State,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RetryPhase {
    Fast,
    Slow,
}

enum State {
    Opening {
        result: Receiver<(Instant, anyhow::Result<OpenedDevice>)>,
        deadline: Instant,
    },
    Registered,
    RetryAt(Instant),
}

impl WiredRecovery {
    pub fn due(&self, id: &str) -> bool {
        self.connections
            .get(id)
            .is_none_or(|entry| entry.due(Instant::now()))
    }

    pub fn opening(&self, id: &str) -> bool {
        self.connections
            .get(id)
            .is_some_and(|entry| matches!(entry.state, State::Opening { .. }))
    }

    pub fn stale(
        &mut self,
        present: &HashMap<String, u8>,
        lost: impl Fn(&str) -> bool,
    ) -> HashSet<String> {
        self.stale_at(present, lost, Instant::now())
    }

    fn stale_at(
        &mut self,
        present: &HashMap<String, u8>,
        lost: impl Fn(&str) -> bool,
        now: Instant,
    ) -> HashSet<String> {
        let mut stale = HashSet::new();
        for (id, entry) in &mut self.connections {
            entry.detached = if let Some(&address) = present.get(id) {
                entry.absent_since = None;
                address != entry.address
            } else {
                // A missed descriptor can hide a healthy device. An unregistered result,
                // however, must never cross a gap in the observed USB attachment.
                if matches!(entry.state, State::Opening { .. }) {
                    entry.backoff(now);
                }
                now.duration_since(*entry.absent_since.get_or_insert(now)) >= ABSENCE_GRACE
            };
            if entry.detached || (matches!(entry.state, State::Registered) && lost(id)) {
                stale.insert(id.clone());
            }
        }
        stale
    }

    pub fn forget(&mut self, id: &str) {
        self.connections.remove(id);
    }

    /// A handle lost soon after opening keeps its backoff while the device stays attached.
    pub fn release(&mut self, id: &str) {
        self.release_at(id, Instant::now());
    }

    fn release_at(&mut self, id: &str, now: Instant) {
        let unstable = self.connections.get_mut(id).filter(|entry| {
            !entry.detached
                && entry
                    .registered_at
                    .is_some_and(|at| now.saturating_duration_since(at) < HEALTHY_PERIOD)
        });
        if let Some(entry) = unstable {
            entry.backoff(now);
        } else {
            self.forget(id);
        }
    }

    pub fn registered(&self, id: &str) -> bool {
        self.connections
            .get(id)
            .is_some_and(|entry| matches!(entry.state, State::Registered))
    }

    pub fn registered_ids(&self) -> HashSet<String> {
        self.connections
            .iter()
            .filter(|(_, entry)| matches!(entry.state, State::Registered))
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn incomplete_scan(&self, present: &HashSet<String>) -> bool {
        self.connections.keys().any(|id| !present.contains(id))
    }

    pub fn failure_log_delay(&mut self, id: &str) -> Option<Duration> {
        let entry = self.connections.get_mut(id)?;
        if !matches!(entry.state, State::RetryAt(_)) {
            return None;
        }
        let phase = entry.retry_phase();
        (entry.logged_phase.replace(phase) != Some(phase)).then(|| entry.retry_delay())
    }

    pub fn start(
        &mut self,
        workers: &mut OpenWorkers,
        id: &str,
        address: u8,
        open: impl FnOnce() -> anyhow::Result<OpenedDevice> + Send + 'static,
    ) -> anyhow::Result<()> {
        let now = Instant::now();
        if workers.contains(id) {
            return Ok(());
        }
        let entry = self.connections.entry(id.to_owned()).or_insert(Connection {
            address,
            absent_since: None,
            detached: false,
            registered_at: None,
            attempts: 0,
            logged_phase: None,
            state: State::RetryAt(now),
        });
        if !entry.due(now) {
            return Ok(());
        }
        let (tx, result) = mpsc::sync_channel(1);
        entry.attempts = entry.attempts.saturating_add(1);
        if let Err(error) = workers.spawn(id.to_owned(), move || {
            let opened = open();
            let _ = tx.send((Instant::now(), opened));
        }) {
            entry.backoff(now);
            return Err(error);
        }
        entry.state = State::Opening {
            result,
            deadline: now + OPEN_TIMEOUT,
        };
        Ok(())
    }

    // Only startup may wait. Runtime polls must leave the cooling loops running.
    pub fn poll(
        &mut self,
        id: &str,
        startup_deadline: Option<Instant>,
    ) -> Option<anyhow::Result<OpenedDevice>> {
        let entry = self.connections.get_mut(id)?;
        let State::Opening { result, deadline } = &entry.state else {
            return None;
        };
        let deadline = startup_deadline.map_or(*deadline, |end| end.min(*deadline));
        let received = if startup_deadline.is_some() {
            result.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        } else {
            match result.try_recv() {
                Ok(value) => Ok(value),
                Err(TryRecvError::Empty) if Instant::now() < deadline => return None,
                Err(TryRecvError::Empty) => Err(RecvTimeoutError::Timeout),
                Err(TryRecvError::Disconnected) => Err(RecvTimeoutError::Disconnected),
            }
        };
        let outcome = match received {
            // A slow sibling can delay polling even when this open finished on time.
            Ok((finished, value)) if finished <= deadline => value.and_then(|opened| {
                anyhow::ensure!(
                    opened.fan.as_ref().is_none_or(|fan| !fan.transport_lost()),
                    "Device disconnected while opening"
                );
                Ok(opened)
            }),
            Ok(_) | Err(RecvTimeoutError::Timeout) => Err(anyhow::anyhow!(
                "Device opening timed out. Retry will wait for the current worker to finish."
            )),
            Err(RecvTimeoutError::Disconnected) => Err(anyhow::anyhow!(
                "Device open worker exited without a result"
            )),
        };
        if outcome.is_ok() {
            entry.state = State::Registered;
            entry.registered_at = Some(Instant::now());
        } else {
            entry.backoff(Instant::now());
        }
        Some(outcome)
    }
}

impl Connection {
    fn due(&self, now: Instant) -> bool {
        self.absent_since.is_none() && matches!(self.state, State::RetryAt(at) if now >= at)
    }

    fn retry_phase(&self) -> RetryPhase {
        if self.attempts > FAST_RETRIES {
            RetryPhase::Slow
        } else {
            RetryPhase::Fast
        }
    }

    fn retry_delay(&self) -> Duration {
        match self.retry_phase() {
            RetryPhase::Fast => Duration::from_secs(1 << self.attempts.saturating_sub(1).min(4)),
            RetryPhase::Slow => SLOW_RETRY,
        }
    }

    fn backoff(&mut self, now: Instant) {
        self.state = State::RetryAt(now + self.retry_delay());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lianli_shared::device_id::DeviceFamily;
    use lianli_shared::id::DeviceId;

    const HS2: &str = "hid:0416:8051:1-1";
    const FLEX: &str = "hid:43a8:0104:1-2";
    const OTHER_FLEX: &str = "hid:43a8:0104:1-3";

    fn opened(id: &str) -> OpenedDevice {
        let family = if id == HS2 {
            DeviceFamily::HydroShift2OledCurveLed
        } else {
            DeviceFamily::WiredReceiver
        };
        OpenedDevice {
            id: DeviceId::wired(id),
            family,
            capabilities: family.capabilities(),
            transport_kind: family.transport_kind(),
            model_name: String::new(),
            firmware: None,
            sensors: None,
            fan: None,
            lcd: None,
            rgb: Vec::new(),
            aio: None,
            shared_hid: None,
            shared_usb: None,
        }
    }

    fn retry_now(recovery: &mut WiredRecovery, id: &str) {
        let State::RetryAt(at) = &mut recovery.connections.get_mut(id).unwrap().state else {
            panic!("expected a retry for {id}");
        };
        *at = Instant::now();
    }

    #[test]
    fn retrying_one_flex_does_not_reopen_hs2_or_another_flex() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        let devices = [(HS2, 2), (FLEX, 3), (OTHER_FLEX, 4)];
        for (id, address) in devices {
            recovery
                .start(&mut workers, id, address, move || {
                    anyhow::ensure!(id != FLEX, "interface busy");
                    Ok(opened(id))
                })
                .unwrap();
        }
        workers.finish();
        for (id, _) in devices {
            assert_eq!(recovery.poll(id, None).unwrap().is_ok(), id != FLEX);
        }

        retry_now(&mut recovery, FLEX);
        for (id, address) in devices {
            assert_eq!(recovery.due(id), id == FLEX);
            recovery
                .start(&mut workers, id, address, move || Ok(opened(id)))
                .unwrap();
            assert_eq!(workers.contains(id), id == FLEX);
        }
        workers.finish();
        assert!(recovery.poll(FLEX, None).unwrap().is_ok());
        assert!(devices.iter().all(|(id, _)| recovery.registered(id)));
    }

    #[test]
    fn only_unconfirmed_absence_gets_a_grace_period() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        recovery
            .start(&mut workers, HS2, 2, || Ok(opened(HS2)))
            .unwrap();
        workers.finish();
        recovery.poll(HS2, None).unwrap().unwrap();

        let present = HashMap::from([(HS2.to_owned(), 2)]);
        let absent = HashMap::new();
        let stale = HashSet::from([HS2.to_owned()]);
        assert_eq!(recovery.stale(&absent, |_| true), stale);
        assert_eq!(recovery.stale(&present, |id| id == HS2), stale);
        let replaced = HashMap::from([(HS2.to_owned(), 5)]);
        assert_eq!(recovery.stale(&replaced, |_| false), stale);

        let now = Instant::now();
        let mut poll = |devices: &HashMap<String, u8>, seconds| {
            recovery.stale_at(devices, |_| false, now + Duration::from_secs(seconds))
        };
        assert!(poll(&absent, 0).is_empty());
        assert!(poll(&present, 1).is_empty());
        assert!(poll(&absent, 2).is_empty());
        assert!(poll(&absent, 3).is_empty());
        assert_eq!(poll(&absent, 4), stale);
        assert_eq!(recovery.registered_ids(), stale);
        recovery.forget(HS2);
        assert!(recovery.registered_ids().is_empty());
    }

    #[test]
    fn a_controller_that_keeps_dropping_after_opening_backs_off_until_it_stays_up() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        let present = HashMap::from([(HS2.to_owned(), 2)]);
        let mut reopen = |recovery: &mut WiredRecovery| {
            recovery
                .start(&mut workers, HS2, 2, || Ok(opened(HS2)))
                .unwrap();
            workers.finish();
            recovery.poll(HS2, None).unwrap().unwrap();
        };
        for delay in [1, 2, 4, 8, 16] {
            reopen(&mut recovery);
            let now = Instant::now();
            for id in recovery.stale_at(&present, |_| true, now) {
                recovery.release_at(&id, now);
            }
            let entry = &recovery.connections[HS2];
            assert!(!entry.due(now + Duration::from_secs(delay) - Duration::from_nanos(1)));
            assert!(entry.due(now + Duration::from_secs(delay)));
            retry_now(&mut recovery, HS2);
        }
        reopen(&mut recovery);
        let later = Instant::now() + HEALTHY_PERIOD;
        for id in recovery.stale_at(&present, |_| true, later) {
            recovery.release_at(&id, later);
        }
        assert!(recovery.due(HS2));

        reopen(&mut recovery);
        let moved = HashMap::from([(HS2.to_owned(), 5)]);
        let now = Instant::now();
        for id in recovery.stale_at(&moved, |_| true, now) {
            recovery.release_at(&id, now);
        }
        assert!(recovery.due(HS2));
        assert!(!recovery.registered(HS2));
    }

    #[test]
    fn a_missed_poll_discards_the_pending_result_without_resetting_backoff() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        recovery
            .start(&mut workers, FLEX, 3, || Ok(opened(FLEX)))
            .unwrap();
        workers.finish();
        let now = Instant::now();
        let present = HashMap::from([(FLEX.to_owned(), 3)]);
        assert!(recovery
            .stale_at(&HashMap::new(), |_| false, now)
            .is_empty());
        assert!(recovery.stale_at(&present, |_| false, now).is_empty());
        assert!(recovery.poll(FLEX, None).is_none());
        assert!(recovery.registered_ids().is_empty());
        assert!(!recovery.connections[FLEX].due(now));
        assert!(recovery.connections[FLEX].due(now + Duration::from_secs(1)));
    }

    #[test]
    fn same_port_replacement_discards_the_old_open_result() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        let (release, wait) = mpsc::channel();
        recovery
            .start(&mut workers, FLEX, 3, move || {
                wait.recv()?;
                Ok(opened(FLEX))
            })
            .unwrap();
        let present = HashMap::from([(FLEX.to_owned(), 6)]);
        for id in recovery.stale(&present, |_| false) {
            recovery.forget(&id);
        }
        recovery
            .start(&mut workers, FLEX, 6, || Ok(opened(FLEX)))
            .unwrap();
        release.send(()).unwrap();
        workers.finish();
        assert!(recovery.poll(FLEX, None).is_none());
        assert!(!recovery.registered(FLEX));

        recovery
            .start(&mut workers, FLEX, 6, || Ok(opened(FLEX)))
            .unwrap();
        workers.finish();
        recovery.poll(FLEX, None).unwrap().unwrap();
        assert!(recovery.registered(FLEX));
        assert!(recovery.stale(&present, |_| false).is_empty());
    }

    #[test]
    fn runtime_poll_returns_while_opening_and_ignores_a_late_success_after_timeout() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        let (release, wait) = mpsc::channel();
        recovery
            .start(&mut workers, FLEX, 3, move || {
                wait.recv()?;
                Ok(opened(FLEX))
            })
            .unwrap();
        assert!(recovery.poll(FLEX, None).is_none());
        assert!(recovery.opening(FLEX));
        assert!(!recovery.due(FLEX));
        let entry = recovery.connections.get_mut(FLEX).unwrap();
        let State::Opening { deadline, .. } = &mut entry.state else {
            panic!("expected an outstanding open");
        };
        *deadline = Instant::now();
        assert!(matches!(recovery.poll(FLEX, None), Some(Err(_))));
        assert!(!recovery.opening(FLEX));
        retry_now(&mut recovery, FLEX);
        recovery
            .start(&mut workers, FLEX, 3, || Ok(opened(FLEX)))
            .unwrap();
        release.send(()).unwrap();
        workers.finish();
        assert!(recovery.poll(FLEX, None).is_none());
        assert!(!recovery.registered(FLEX));
    }

    #[test]
    fn successive_curve_address_changes_leave_a_healthy_flex_registered() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        recovery
            .start(&mut workers, FLEX, 3, || Ok(opened(FLEX)))
            .unwrap();
        workers.finish();
        recovery.poll(FLEX, None).unwrap().unwrap();
        for address in [2, 5, 8] {
            let present = HashMap::from([(FLEX.to_owned(), 3), (HS2.to_owned(), address)]);
            for stale in recovery.stale(&present, |_| false) {
                assert_eq!(stale, HS2);
                recovery.forget(&stale);
            }
            assert!(recovery.due(HS2));
            assert!(!recovery.due(FLEX));
            recovery
                .start(&mut workers, HS2, address, || Ok(opened(HS2)))
                .unwrap();
            recovery
                .start(&mut workers, FLEX, 3, || anyhow::bail!("duplicate open"))
                .unwrap();
            assert!(!workers.contains(FLEX));
            workers.finish();
            recovery.poll(HS2, None).unwrap().unwrap();
            assert!(recovery.registered(HS2) && recovery.registered(FLEX));
            assert!(recovery.stale(&present, |_| false).is_empty());
        }
    }

    #[test]
    fn a_late_poll_uses_the_completion_time_and_the_earlier_deadline() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        let expired = Instant::now() - Duration::from_secs(1);
        for (id, address) in [(HS2, 2), (FLEX, 3), (OTHER_FLEX, 4)] {
            recovery
                .start(&mut workers, id, address, move || Ok(opened(id)))
                .unwrap();
        }
        workers.finish();
        let end = Instant::now();
        let entry = recovery.connections.get_mut(HS2).unwrap();
        let State::Opening { deadline, .. } = &mut entry.state else {
            panic!("expected an outstanding open");
        };
        *deadline = expired;
        assert!(matches!(recovery.poll(HS2, None), Some(Err(_))));
        assert!(matches!(recovery.poll(FLEX, Some(expired)), Some(Err(_))));
        recovery.poll(OTHER_FLEX, Some(end)).unwrap().unwrap();
        assert_eq!(
            recovery.registered_ids(),
            HashSet::from([OTHER_FLEX.to_owned()])
        );
    }

    #[test]
    fn a_transport_lost_during_open_backs_off_instead_of_registering() {
        struct Lost;
        impl lianli_devices::traits::FanDevice for Lost {
            fn set_fan_speed(&self, _: u8, _: u8) -> anyhow::Result<()> {
                unreachable!()
            }
            fn set_fan_speeds(&self, _: &[u8]) -> anyhow::Result<()> {
                unreachable!()
            }
            fn read_fan_rpm(&self) -> anyhow::Result<Vec<u16>> {
                unreachable!()
            }
            fn fan_slot_count(&self) -> u8 {
                0
            }
            fn transport_lost(&self) -> bool {
                true
            }
        }
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        for delay in [1, 2, 4] {
            recovery
                .start(&mut workers, HS2, 2, || {
                    let mut device = opened(HS2);
                    device.fan = Some(Box::new(Lost));
                    Ok(device)
                })
                .unwrap();
            workers.finish();
            let before = Instant::now();
            assert!(matches!(recovery.poll(HS2, None), Some(Err(_))));
            assert!(!recovery.registered(HS2));
            assert!(!recovery.connections[HS2].due(before + Duration::from_secs(delay - 1)));
            retry_now(&mut recovery, HS2);
        }
    }

    fn reach_slow_retries(recovery: &mut WiredRecovery, workers: &mut OpenWorkers) {
        for attempt in 0..=FAST_RETRIES + 1 {
            if attempt > 0 {
                retry_now(recovery, FLEX);
            }
            recovery
                .start(workers, FLEX, 3, || anyhow::bail!("busy"))
                .unwrap();
            workers.finish();
            let before = Instant::now();
            assert!(matches!(recovery.poll(FLEX, None), Some(Err(_))));
            let delay = Duration::from_secs(match attempt {
                0 => 1,
                1 => 2,
                2 => 4,
                3 => 8,
                _ if attempt < FAST_RETRIES => 16,
                _ => 60,
            });
            let entry = &recovery.connections[FLEX];
            assert!(!entry.due(before + delay - Duration::from_nanos(1)));
            assert!(entry.due(Instant::now() + delay));
            let expected = (attempt == 0 || attempt == FAST_RETRIES).then_some(delay);
            assert_eq!(recovery.failure_log_delay(FLEX), expected);
            assert_eq!(recovery.failure_log_delay(FLEX), None);
        }
    }

    #[test]
    fn slow_retries_continue_without_replug_and_log_only_transitions() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        reach_slow_retries(&mut recovery, &mut workers);
        assert!(recovery.stale(&HashMap::new(), |_| false).is_empty());
        let present = HashMap::from([(FLEX.to_owned(), 3)]);
        assert!(recovery.stale(&present, |_| false).is_empty());
        assert!(!recovery.due(FLEX));
        retry_now(&mut recovery, FLEX);
        recovery
            .start(&mut workers, FLEX, 3, || Ok(opened(FLEX)))
            .unwrap();
        workers.finish();
        recovery.poll(FLEX, None).unwrap().unwrap();
        assert!(recovery.registered(FLEX));
    }

    #[test]
    fn confirmed_disconnect_and_replug_restart_with_a_fresh_retry_budget() {
        let mut recovery = WiredRecovery::default();
        let mut workers = OpenWorkers::default();
        reach_slow_retries(&mut recovery, &mut workers);
        let absent = HashMap::new();
        let now = Instant::now();
        assert!(recovery.stale_at(&absent, |_| false, now).is_empty());
        for id in recovery.stale_at(&absent, |_| false, now + ABSENCE_GRACE) {
            recovery.forget(&id);
        }
        assert!(recovery.due(FLEX));
        recovery
            .start(&mut workers, FLEX, 3, || anyhow::bail!("busy"))
            .unwrap();
        workers.finish();
        assert!(matches!(recovery.poll(FLEX, None), Some(Err(_))));
        assert_eq!(
            recovery.failure_log_delay(FLEX),
            Some(Duration::from_secs(1))
        );
        retry_now(&mut recovery, FLEX);
        recovery
            .start(&mut workers, FLEX, 3, || Ok(opened(FLEX)))
            .unwrap();
        workers.finish();
        recovery.poll(FLEX, None).unwrap().unwrap();
        assert!(recovery.registered(FLEX));
    }
}
