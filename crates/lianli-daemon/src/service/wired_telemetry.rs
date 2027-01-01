use super::suspend::ResumeWatch;
use lianli_devices::traits::FanDevice;
use lianli_shared::device_id::UsbId;
use lianli_shared::sensors::SensorReading;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tracing::warn;

const MAX_AGE: Duration = Duration::from_secs(5);
const RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(super) struct WiredTelemetry {
    workers: HashMap<String, Worker>,
    retry_at: HashMap<String, Instant>,
    resume: Option<ResumeWatch>,
}

pub(super) struct Sample {
    pub coolant: Option<SensorReading>,
    pub pump: Option<u16>,
    pub fans: Option<Vec<u16>>,
    pub observed_at: Instant,
}

impl Sample {
    fn fresh(mut self, now: Instant) -> Option<Self> {
        if now.checked_duration_since(self.observed_at)? >= MAX_AGE {
            return None;
        }
        self.coolant = self.coolant.filter(|reading| {
            reading.value.is_finite()
                && reading.value > 0.0
                && reading.value <= 100.0
                && now
                    .checked_duration_since(reading.observed_at)
                    .is_some_and(|age| age < MAX_AGE)
        });
        Some(self)
    }
}

struct Worker {
    owner: Weak<dyn FanDevice>,
    request: Option<mpsc::SyncSender<()>>,
    results: mpsc::Receiver<Sample>,
    stop: Arc<AtomicBool>,
    task: Option<JoinHandle<()>>,
    pending: bool,
}

impl Worker {
    fn start(device: &Arc<dyn FanDevice>) -> std::io::Result<Self> {
        let (request, requests) = mpsc::sync_channel(1);
        let (send, results) = mpsc::sync_channel(1);
        let owner = Arc::downgrade(device);
        let weak = owner.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&stop);
        let task = thread::Builder::new()
            .name("wired-telemetry".into())
            .spawn(move || {
                let stopping =
                    || cancel.load(Ordering::Acquire) || lianli_transport::usb::shutting_down();
                while requests.recv().is_ok() {
                    let Some(dev) = weak.upgrade() else { break };
                    if stopping() {
                        break;
                    }
                    let observed_at = Instant::now();
                    let coolant = dev.poll_coolant_reading();
                    if stopping() {
                        break;
                    }
                    let pump = dev.read_pump_rpm();
                    if stopping() {
                        break;
                    }
                    let fans = dev.read_fan_rpm().ok();
                    drop(dev);
                    if stopping()
                        || send
                            .try_send(Sample {
                                coolant,
                                pump,
                                fans,
                                observed_at,
                            })
                            .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            owner,
            request: Some(request),
            results,
            stop,
            task: Some(task),
            pending: false,
        })
    }

    fn cancel(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.request.take();
    }

    fn finished(&self) -> bool {
        self.task.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn join(&mut self) {
        if self.task.take().is_some_and(|task| task.join().is_err()) {
            warn!("Wired telemetry worker panicked");
        }
    }

    fn poll(&mut self, device: &Arc<dyn FanDevice>) -> Option<Sample> {
        if !self.owner.ptr_eq(&Arc::downgrade(device)) {
            self.cancel();
            return None;
        }
        let request = self.request.as_ref()?;
        // A slow read consumes a poll slot. Never queue a second survey behind it.
        let previous = if self.pending {
            self.results.try_recv().ok()?.fresh(Instant::now())
        } else {
            None
        };
        self.pending = request.try_send(()).is_ok();
        previous
    }
}

pub(super) fn isolated(id: &str) -> bool {
    matches!(
        UsbId::from_hid_device_id(id),
        Some(
            UsbId {
                vid: 0x0416,
                pid: 0x8051
            } | UsbId {
                vid: 0x43a8,
                pid: 0x0101..=0x0104
            }
        )
    )
}

impl WiredTelemetry {
    pub fn begin_poll(&mut self) {
        let resumed = self.resume.get_or_insert_with(ResumeWatch::new).resumed();
        self.workers.retain(|id, worker| {
            if resumed {
                worker.cancel();
            }
            if !worker.finished() {
                return true;
            }
            if worker.request.is_some() {
                self.retry_at
                    .insert(id.clone(), Instant::now() + RETRY_DELAY);
            }
            worker.join();
            false
        });
    }

    pub fn poll(&mut self, id: &str, device: &Arc<dyn FanDevice>) -> Option<Sample> {
        if lianli_transport::usb::shutting_down() || device.transport_lost() {
            self.retire(id);
            return None;
        }
        if let Some(worker) = self.workers.get_mut(id) {
            return worker.poll(device);
        }
        if self
            .retry_at
            .get(id)
            .is_some_and(|deadline| Instant::now() < *deadline)
        {
            return None;
        }
        self.retry_at.remove(id);
        match Worker::start(device) {
            Ok(mut worker) => {
                worker.poll(device);
                self.workers.insert(id.to_owned(), worker);
            }
            Err(error) => {
                warn!(%id, %error, "Could not start wired telemetry worker");
                self.retry_at
                    .insert(id.to_owned(), Instant::now() + RETRY_DELAY);
            }
        }
        None
    }

    pub fn retire(&mut self, id: &str) {
        self.retry_at.remove(id);
        if let Some(worker) = self.workers.get_mut(id) {
            worker.cancel();
        }
    }

    pub fn retiring(&self, id: &str) -> bool {
        self.workers
            .get(id)
            .is_some_and(|worker| worker.request.is_none() && !worker.finished())
    }

    pub fn stop(&mut self) {
        for worker in self.workers.values_mut() {
            worker.cancel();
        }
        for (_, mut worker) in self.workers.drain() {
            worker.join();
        }
        self.retry_at.clear();
    }
}

impl Drop for WiredTelemetry {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Controller {
        reads: mpsc::Sender<()>,
        gate: Option<std::sync::Mutex<mpsc::Receiver<()>>>,
    }

    impl FanDevice for Controller {
        fn set_fan_speed(&self, _: u8, _: u8) -> anyhow::Result<()> {
            unreachable!()
        }
        fn set_fan_speeds(&self, _: &[u8]) -> anyhow::Result<()> {
            unreachable!()
        }
        fn read_fan_rpm(&self) -> anyhow::Result<Vec<u16>> {
            self.reads.send(())?;
            if let Some(gate) = &self.gate {
                let _ = gate.lock().unwrap().recv();
            }
            Ok(vec![900])
        }
        fn fan_slot_count(&self) -> u8 {
            1
        }
    }

    fn healthy() -> (Arc<dyn FanDevice>, mpsc::Receiver<()>) {
        let (reads, seen) = mpsc::channel();
        (Arc::new(Controller { reads, gate: None }), seen)
    }

    fn hung() -> (Arc<dyn FanDevice>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (reads, seen) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let gate = Some(std::sync::Mutex::new(gate));
        (Arc::new(Controller { reads, gate }), seen, release)
    }

    fn wait_for<T>(mut ready: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(value) = ready() {
                return value;
            }
            assert!(Instant::now() < deadline, "telemetry did not settle");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_hung_controller_is_read_once_while_its_sibling_keeps_reporting() {
        let mut telemetry = WiredTelemetry::default();
        let (stuck, stuck_reads, release) = hung();
        let (live, _live_reads) = healthy();
        assert!(telemetry.poll("stuck", &stuck).is_none());
        stuck_reads.recv_timeout(Duration::from_secs(5)).unwrap();
        for _ in 0..3 {
            let sample = wait_for(|| {
                telemetry.begin_poll();
                assert!(telemetry.poll("stuck", &stuck).is_none());
                telemetry.poll("live", &live)
            });
            assert_eq!(sample.fans, Some(vec![900]));
        }
        assert!(stuck_reads.try_recv().is_err());
        drop(release);
    }

    #[test]
    fn a_replaced_controller_waits_for_the_old_read_before_reporting_again() {
        let mut telemetry = WiredTelemetry::default();
        let (old, old_reads, release) = hung();
        telemetry.poll("receiver", &old);
        old_reads.recv_timeout(Duration::from_secs(5)).unwrap();
        telemetry.retire("receiver");
        assert!(telemetry.retiring("receiver"));
        let retired = Arc::downgrade(&old);
        drop(old);
        let (new, _new_reads) = healthy();
        telemetry.begin_poll();
        assert!(telemetry.poll("receiver", &new).is_none());
        drop(release);
        let sample = wait_for(|| {
            telemetry.begin_poll();
            telemetry.poll("receiver", &new)
        });
        assert_eq!(sample.fans, Some(vec![900]));
        assert!(retired.upgrade().is_none());
    }

    #[test]
    fn late_samples_cannot_pass_as_current_temperatures() {
        let now = Instant::now();
        let sample = |age, coolant_age| Sample {
            coolant: Some(SensorReading {
                value: 31.0,
                observed_at: now - coolant_age,
            }),
            pump: Some(2200),
            fans: None,
            observed_at: now - age,
        };
        assert!(sample(MAX_AGE, Duration::ZERO).fresh(now).is_none());
        let stale_coolant = sample(Duration::ZERO, MAX_AGE).fresh(now).unwrap();
        assert!(stale_coolant.coolant.is_none());
        assert_eq!(stale_coolant.pump, Some(2200));
        let current = sample(Duration::from_secs(1), Duration::from_secs(1));
        assert!(current.fresh(now).unwrap().coolant.is_some());
    }
}
