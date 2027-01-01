use super::{runtime::TransferHealth, ServiceManager};
use anyhow::{Context, Result};
use lianli_devices::wireless::{WirelessFanType, V2_HID_PID, V2_HID_VID};
use std::collections::{HashMap, HashSet};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::{info, warn};

const DISCOVERY_GRACE: Duration = Duration::from_secs(10);
const RETRY_DELAY: Duration = Duration::from_secs(30);
const HEALTHY_PERIOD: Duration = Duration::from_secs(30);
/// A group restarted for a silent display must run this long before it may be restarted again.
const HEALTHY_PERIOD_AFTER_SILENCE: Duration = Duration::from_secs(300);
const MAX_ATTEMPTS: u8 = 2;
const MAX_TRACKED_GROUPS: usize = 64;
const SETTLE_TIME: Duration = Duration::from_secs(6);

#[derive(Default)]
struct RecoveryState {
    missing_since: Option<Instant>,
    healthy_since: Option<Instant>,
    last_attempt: Option<Instant>,
    attempts: u8,
    exhausted: bool,
    silence_seen: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Decision {
    Wait,
    Reboot,
    Exhausted,
}

enum Presence {
    Absent,
    Silent,
    Partial,
    Complete,
}

impl RecoveryState {
    fn observe(&mut self, now: Instant, presence: Presence) -> Decision {
        match presence {
            Presence::Complete => {
                self.missing_since = None;
                let period = if self.silence_seen {
                    HEALTHY_PERIOD_AFTER_SILENCE
                } else {
                    HEALTHY_PERIOD
                };
                if now.duration_since(*self.healthy_since.get_or_insert(now)) >= period {
                    *self = Self::default();
                }
                return Decision::Wait;
            }
            Presence::Partial => {
                self.healthy_since = None;
                self.missing_since = None;
                return Decision::Wait;
            }
            Presence::Absent => {
                self.healthy_since = None;
                let since = *self.missing_since.get_or_insert(now);
                if now.duration_since(since) < DISCOVERY_GRACE {
                    return Decision::Wait;
                }
            }
            // The failed recreations already served as the grace period.
            Presence::Silent => {
                self.healthy_since = None;
                self.missing_since = None;
                self.silence_seen = true;
            }
        }
        if self
            .last_attempt
            .is_some_and(|last| now.duration_since(last) < RETRY_DELAY)
        {
            return Decision::Wait;
        }
        if self.attempts < MAX_ATTEMPTS {
            Decision::Reboot
        } else if !self.exhausted {
            self.exhausted = true;
            Decision::Exhausted
        } else {
            Decision::Wait
        }
    }

    fn attempted(&mut self, now: Instant) {
        self.attempts += 1;
        self.last_attempt = Some(now);
    }
}

type UsbLocation = (u8, Vec<u8>);

fn same_hub(first: &UsbLocation, second: &UsbLocation) -> bool {
    first.0 == second.0
        && first.1.len() > 1
        && second.1.len() > 1
        && first.1[..first.1.len() - 1] == second.1[..second.1.len() - 1]
}

#[derive(Clone, Copy)]
enum Owner {
    Wired(u16),
    Wireless([u8; 6]),
}

struct Group {
    id: String,
    owner: Owner,
    location: UsbLocation,
    lcd_pid: u16,
    expected: u8,
    members: HashSet<String>,
    health: TransferHealth,
}

impl Group {
    fn presence(&self) -> Presence {
        if self.members.is_empty() {
            Presence::Absent
        } else if self.health == TransferHealth::Silent {
            Presence::Silent
        } else if self.members.len() == usize::from(self.expected)
            && self.health == TransferHealth::Running
        {
            Presence::Complete
        } else {
            Presence::Partial
        }
    }

    fn note_health(&mut self, displays: &HashMap<String, TransferHealth>) {
        self.health = self
            .members
            .iter()
            .filter_map(|id| displays.get(id))
            .copied()
            .max()
            .unwrap_or_default();
    }

    fn anchor(&self) -> (u16, u16) {
        match self.owner {
            Owner::Wired(pid) => (0x43a8, pid),
            Owner::Wireless(_) => (V2_HID_VID, V2_HID_PID),
        }
    }

    fn blocks(&self, id: &str) -> bool {
        if id == self.id || self.owns_target(id) {
            return true;
        }
        let (vid, pid) = self.anchor();
        let path = lianli_shared::device_id::usb_port_path(self.location.0, 0, &self.location.1);
        id == format!("hid:{vid:04x}:{pid:04x}:{path}")
    }

    fn owns_target(&self, identity: &str) -> bool {
        let prefix = format!("hid:1cbe:{:04x}:{}-", self.lcd_pid, self.location.0);
        let Some(path) = identity.strip_prefix(&prefix) else {
            return false;
        };
        let Some(ports) = path
            .split('.')
            .map(|port| port.parse::<u8>().ok())
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        same_hub(&self.location, &(self.location.0, ports))
    }
}

struct Job {
    group: Arc<Group>,
    stop: Arc<AtomicBool>,
    worker: JoinHandle<Result<bool>>,
}

#[derive(Default)]
pub(super) struct LcdGroupRecovery {
    states: HashMap<String, RecoveryState>,
    job: Option<Job>,
    settling: Option<(Arc<Group>, Instant)>,
    silent_without_group: HashSet<String>,
}

impl LcdGroupRecovery {
    pub(super) fn busy(&self) -> bool {
        self.job.is_some() || self.settling.is_some()
    }

    pub(super) fn blocks(&self, id: &str) -> bool {
        self.job.as_ref().is_some_and(|job| job.group.blocks(id))
            || self
                .settling
                .as_ref()
                .is_some_and(|(group, _)| group.blocks(id))
    }

    pub(super) fn poll(&mut self) {
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.worker.is_finished())
        {
            self.finish_job(false);
        }
        if self
            .settling
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() >= *until)
        {
            self.settling = None;
        }
    }

    fn finish_job(&mut self, cancel: bool) {
        let Some(job) = self.job.take() else { return };
        if cancel {
            job.stop.store(true, Ordering::Release);
        }
        match job.worker.join() {
            Ok(Ok(true)) => {
                info!(device_id = %job.group.id, "LCD group reboot sent; waiting for USB rediscovery")
            }
            Ok(Ok(false)) => return,
            Ok(Err(error)) if !cancel => {
                warn!(device_id = %job.group.id, %error, "LCD group recovery failed")
            }
            Ok(Err(_)) => {}
            Err(_) => warn!(device_id = %job.group.id, "LCD group recovery worker panicked"),
        }
        if !cancel {
            self.settling = Some((job.group, Instant::now() + SETTLE_TIME));
        }
    }

    pub(super) fn stop(&mut self) {
        self.finish_job(true);
        self.settling = None;
    }
}

impl Drop for LcdGroupRecovery {
    fn drop(&mut self) {
        self.stop();
    }
}

impl ServiceManager {
    pub(super) fn recover_lcd_groups(&mut self) {
        self.lcd_group_recovery.poll();
        if self.lcd_group_recovery.busy()
            || self.startup_image_job.is_some()
            || !self.startup_image_quarantine.is_empty()
            || self.display_switch.is_some()
            || self.pixel_clean_preparation.is_some()
            || !self.pixel_clean_sessions.is_empty()
            || lianli_transport::usb::shutting_down()
        {
            return;
        }
        let wireless = self.wireless.devices();
        let mut groups = self.lcd_recovery_groups(&wireless);
        let Some(displays) = self.display_transfer_health() else {
            return;
        };
        for group in &mut groups {
            group.note_health(&displays);
        }
        self.warn_silent_without_group(&groups, &displays);
        let now = Instant::now();
        // A receiver disappearing and returning does not prove its displays recovered.
        self.lcd_group_recovery.states.retain(|id, state| {
            if groups.iter().any(|group| group.id == *id) {
                return true;
            }
            state.missing_since = None;
            state.healthy_since = None;
            state.attempts > 0
        });
        for group in groups {
            let states = &mut self.lcd_group_recovery.states;
            let silent = matches!(group.presence(), Presence::Silent);
            if !states.contains_key(&group.id)
                && ((!group.members.is_empty() && !silent) || states.len() >= MAX_TRACKED_GROUPS)
            {
                continue;
            }
            let state = states.entry(group.id.clone()).or_default();
            match state.observe(now, group.presence()) {
                Decision::Wait => continue,
                Decision::Exhausted if silent => {
                    warn!(device_id = %group.id, "A display in this LCD group still does not answer after two restarts; power-cycle the group");
                    continue;
                }
                Decision::Exhausted => {
                    warn!(device_id = %group.id, "LCD group is still absent after two recovery attempts; check USB/power connections and power-cycle the group");
                    continue;
                }
                Decision::Reboot => {}
            }
            if self.registry.wired.opening(&group.id)
                || self.registry.open_workers.contains(&group.id)
                || self.display_recovery.any_busy(|id| group.owns_target(id))
            {
                continue;
            }
            if silent {
                warn!(device_id = %group.id, "A display in this LCD group stopped answering while attached; restarting the group");
            } else {
                let Some(targets) = self.targets.try_lock_for(Duration::from_millis(50)) else {
                    continue;
                };
                if targets
                    .values()
                    .any(|target| group.owns_target(&target.device_identity))
                {
                    continue;
                }
            }
            state.attempted(now);
            let stop = Arc::new(AtomicBool::new(false));
            let worker_stop = Arc::clone(&stop);
            let receiver = self.registry.fan_devices.get(&group.id).cloned();
            let radio = self.wireless.clone();
            let hid_backend = self.hid_backend();
            let group = Arc::new(group);
            let probe = Arc::clone(&group);
            let worker = std::thread::Builder::new()
                .name("lcd-group-recovery".into())
                .spawn(move || {
                    if worker_stop.load(Ordering::Acquire) || lianli_transport::usb::shutting_down()
                    {
                        return Ok(false);
                    }
                    if !silent && !group_still_missing(&probe, hid_backend)? {
                        return Ok(false);
                    }
                    if worker_stop.load(Ordering::Acquire) || lianli_transport::usb::shutting_down()
                    {
                        return Ok(false);
                    }
                    match &probe.owner {
                        Owner::Wired(_) => receiver
                            .context("LCD receiver disconnected")?
                            .reboot_lcd_group(&worker_stop)?,
                        Owner::Wireless(mac) => radio.reboot_lcd_group_once(mac)?,
                    }
                    Ok(true)
                });
            match worker {
                Ok(worker) => {
                    self.lcd_group_recovery.job = Some(Job {
                        group,
                        stop,
                        worker,
                    })
                }
                Err(error) => {
                    warn!(device_id = %group.id, %error, "Cannot start LCD group recovery")
                }
            }
            break;
        }
    }

    /// `None` when the display list is busy, so the caller can ask again next poll.
    fn display_transfer_health(&self) -> Option<HashMap<String, TransferHealth>> {
        let mut displays: HashMap<_, _> = self
            .lcd_transfer_recovery
            .iter()
            .map(|(id, recovery)| {
                (
                    id.clone(),
                    recovery.health().max(TransferHealth::Recovering),
                )
            })
            .collect();
        let targets = self.targets.try_lock_for(Duration::from_millis(50))?;
        for target in targets.values() {
            let health = displays.entry(target.device_identity.clone()).or_default();
            *health = (*health).max(target.transfer_health());
        }
        Some(displays)
    }

    fn warn_silent_without_group(
        &mut self,
        groups: &[Group],
        displays: &HashMap<String, TransferHealth>,
    ) {
        let reported = &mut self.lcd_group_recovery.silent_without_group;
        reported.retain(|id| {
            displays
                .get(id)
                .is_some_and(|health| *health != TransferHealth::Running)
        });
        for display in &self.registry.cached_usb_devices {
            let id = &display.device_id;
            if matches!(
                display.family,
                lianli_shared::device_id::DeviceFamily::SlInfFlexLcd
                    | lianli_shared::device_id::DeviceFamily::TlFlexLcd
            ) && displays.get(id) == Some(&TransferHealth::Silent)
                && !groups.iter().any(|group| group.members.contains(id))
                && reported.insert(id.clone())
            {
                warn!(device_id = %id, "This display stopped answering while attached, and no controller is known that can restart it");
            }
        }
    }

    fn lcd_recovery_groups(
        &self,
        wireless: &[lianli_devices::wireless::DiscoveredDevice],
    ) -> Vec<Group> {
        let mut groups = Vec::new();
        let mut covered_macs = HashSet::new();
        for receiver in &self.registry.cached_usb_devices {
            let lcd_pid = match (receiver.vid, receiver.pid) {
                (0x43a8, 0x0102) => 0xa018,
                (0x43a8, 0x0104) => 0xa019,
                _ => continue,
            };
            let Some(device) = self.registry.fan_devices.get(&receiver.device_id) else {
                continue;
            };
            let Some(expected) = device.lcd_group_size().filter(|count| *count > 0) else {
                continue;
            };
            let Some(location) = self.registry.usb_locations.get(&receiver.device_id) else {
                continue;
            };
            if let Some(mac) = device.wireless_link_mac() {
                covered_macs.insert(mac);
            }
            groups.push(Group {
                id: receiver.device_id.clone(),
                owner: Owner::Wired(receiver.pid),
                location: location.clone(),
                lcd_pid,
                expected,
                members: HashSet::new(),
                health: TransferHealth::Running,
            });
        }
        for device in wireless {
            if covered_macs.contains(&device.mac) {
                continue;
            }
            let Some(expected) = device.lcd_group_size().filter(|count| *count > 0) else {
                continue;
            };
            let lcd_pid = match device.fan_type {
                WirelessFanType::Slv3Led | WirelessFanType::Slv3Lcd => 0x0005,
                WirelessFanType::Tlv2Led | WirelessFanType::Tlv2Lcd => 0x0006,
                WirelessFanType::TlV3 { .. } => 0xa018,
                WirelessFanType::SlInfV3 { .. } => 0xa019,
                _ => continue,
            };
            let mut mappings = self
                .registry
                .v2_hid_entries
                .iter()
                .filter(|entry| entry.mac == device.mac);
            let Some(mapping) = mappings.next() else {
                continue;
            };
            if mappings.next().is_some() {
                continue;
            }
            groups.push(Group {
                id: format!("wireless:{}", device.mac_str()),
                owner: Owner::Wireless(device.mac),
                location: (mapping.bus, mapping.port_numbers.clone()),
                lcd_pid,
                expected,
                members: HashSet::new(),
                health: TransferHealth::Running,
            });
        }
        let ambiguous: HashSet<_> = groups
            .iter()
            .filter(|group| {
                groups
                    .iter()
                    .any(|other| group.id != other.id && same_hub(&group.location, &other.location))
            })
            .map(|group| group.id.clone())
            .collect();
        groups.retain(|group| !ambiguous.contains(&group.id) && group.location.1.len() > 1);
        groups.retain_mut(|group| {
            for lcd in self
                .registry
                .cached_usb_devices
                .iter()
                .filter(|lcd| lcd.vid == 0x1cbe && lcd.pid == group.lcd_pid)
            {
                let Some(location) = self.registry.usb_locations.get(&lcd.device_id) else {
                    return false;
                };
                if same_hub(&group.location, location) {
                    group.members.insert(lcd.device_id.clone());
                }
            }
            true
        });
        groups
    }
}

fn confirmed_absent(group: &Group, devices: &[((u16, u16), UsbLocation)]) -> bool {
    if !group.members.is_empty() {
        return false;
    }
    let mut anchor_present = false;
    for (id, location) in devices {
        if location.0 != group.location.0 {
            continue;
        }
        if location.1.is_empty() {
            return false;
        }
        if location == &group.location && *id == group.anchor() {
            anchor_present = true;
        } else if same_hub(&group.location, location) {
            return false;
        }
    }
    anchor_present
}

fn group_still_missing(
    group: &Group,
    hid_backend: lianli_shared::config::HidBackend,
) -> Result<bool> {
    if let Owner::Wireless(mac) = &group.owner {
        let entries = lianli_devices::wireless::query_v2_hid_macs(hid_backend);
        let matches: Vec<_> = entries.iter().filter(|entry| entry.mac == *mac).collect();
        if matches.len() != 1
            || (matches[0].bus, &matches[0].port_numbers) != (group.location.0, &group.location.1)
        {
            return Ok(false);
        }
    }
    let mut relevant = Vec::new();
    for device in lianli_transport::usb_context::devices()?.iter() {
        let descriptor = device.device_descriptor()?;
        let id = (descriptor.vendor_id(), descriptor.product_id());
        if id == (0x1cbe, group.lcd_pid)
            || matches!(id, (0x43a8, 0x0102 | 0x0104) | (V2_HID_VID, V2_HID_PID))
        {
            relevant.push((id, (device.bus_number(), device.port_numbers()?)));
        }
    }
    Ok(confirmed_absent(group, &relevant))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Presence::{Absent, Complete, Partial, Silent};

    fn flex_group() -> Group {
        Group {
            id: "hid:43a8:0102:3-2.7.5".into(),
            owner: Owner::Wired(0x0102),
            location: (3, vec![2, 7, 5]),
            lcd_pid: 0xa018,
            expected: 3,
            members: HashSet::new(),
            health: TransferHealth::Running,
        }
    }

    #[test]
    fn attached_display_that_stays_silent_restarts_the_group_twice_at_most() {
        let now = Instant::now();
        let mut state = RecoveryState::default();
        assert_eq!(state.observe(now, Silent), Decision::Reboot);
        state.attempted(now);
        assert_eq!(
            state.observe(now + Duration::from_secs(8), Absent),
            Decision::Wait
        );
        assert_eq!(
            state.observe(now + RETRY_DELAY - Duration::from_millis(1), Silent),
            Decision::Wait
        );
        let second = now + RETRY_DELAY;
        assert_eq!(state.observe(second, Silent), Decision::Reboot);
        state.attempted(second);
        assert_eq!(
            state.observe(second + RETRY_DELAY, Silent),
            Decision::Exhausted
        );
        assert_eq!(
            state.observe(second + RETRY_DELAY * 100, Silent),
            Decision::Wait
        );
    }

    #[test]
    fn group_rearms_only_after_every_display_runs_again() {
        let now = Instant::now();
        let mut state = RecoveryState::default();
        state.attempted(now);
        state.attempted(now + RETRY_DELAY);
        let mut group = flex_group();
        group.members = ["1", "2", "3"]
            .map(|port| format!("hid:1cbe:a018:3-2.7.{port}"))
            .into();
        let retrying = HashMap::from([(
            "hid:1cbe:a018:3-2.7.2".to_string(),
            TransferHealth::Recovering,
        )]);
        group.note_health(&retrying);
        let mut at = now + RETRY_DELAY * 2;
        for _ in 0..3 {
            assert_eq!(state.observe(at, group.presence()), Decision::Wait);
            at += HEALTHY_PERIOD;
        }
        group.health = TransferHealth::Silent;
        assert_eq!(state.observe(at, group.presence()), Decision::Exhausted);

        let frozen = HashMap::from([
            ("hid:1cbe:a018:3-2.7.3".to_string(), TransferHealth::Silent),
            ("hid:1cbe:a018:3-2.8.1".to_string(), TransferHealth::Silent),
        ]);
        group.note_health(&HashMap::new());
        state.observe(at, group.presence());
        state.observe(at + HEALTHY_PERIOD * 2, group.presence());
        group.note_health(&frozen);
        at += HEALTHY_PERIOD * 2;
        assert_eq!(state.observe(at, group.presence()), Decision::Wait);

        group.note_health(&HashMap::new());
        state.observe(at, group.presence());
        at += HEALTHY_PERIOD_AFTER_SILENCE;
        state.observe(at, group.presence());
        group.note_health(&frozen);
        assert_eq!(state.observe(at, group.presence()), Decision::Reboot);
        group.members.clear();
        group.note_health(&HashMap::from([(
            "hid:1cbe:a018:3-2.7.3".to_string(),
            TransferHealth::Silent,
        )]));
        assert!(matches!(group.presence(), Absent));
    }

    #[test]
    fn either_scan_finding_even_one_display_prevents_reboot() {
        let mut group = flex_group();
        let anchor = (group.anchor(), group.location.clone());
        let mut fresh = vec![anchor, ((0x1cbe, 0xa018), (3, vec![2, 8, 1]))];
        assert!(confirmed_absent(&group, &fresh));
        fresh.push(((0x1cbe, 0xa018), (3, vec![2, 7, 1])));
        assert!(!confirmed_absent(&group, &fresh));
        fresh.pop();
        group.members.insert("hid:1cbe:a018:3-2.7.1".into());
        let now = Instant::now();
        let mut state = RecoveryState::default();
        assert_eq!(state.observe(now, Absent), Decision::Wait);
        assert_eq!(
            state.observe(now + DISCOVERY_GRACE, group.presence()),
            Decision::Wait
        );
        assert_eq!(state.observe(now + RETRY_DELAY, Absent), Decision::Wait);
        assert!(!confirmed_absent(&group, &fresh));
    }

    #[test]
    fn fresh_probe_requires_the_expected_receiver_and_an_unambiguous_hub() {
        let group = flex_group();
        assert!(!confirmed_absent(&group, &[]));
        let other = (0x43a8, 0x0104);
        assert!(!confirmed_absent(
            &group,
            &[(other, group.location.clone())]
        ));
        for peer in [(other, (3, vec![2, 7, 4])), ((0x1cbe, 0xa018), (3, vec![]))] {
            let fresh = [(group.anchor(), group.location.clone()), peer];
            assert!(!confirmed_absent(&group, &fresh));
        }
    }

    #[test]
    fn missing_group_gets_grace_and_only_one_delayed_retry() {
        let now = Instant::now();
        let mut state = RecoveryState::default();
        assert_eq!(state.observe(now, Absent), Decision::Wait);
        assert_eq!(
            state.observe(now + DISCOVERY_GRACE - Duration::from_millis(1), Absent),
            Decision::Wait
        );
        let first = now + DISCOVERY_GRACE;
        assert_eq!(state.observe(first, Absent), Decision::Reboot);
        state.attempted(first);
        assert_eq!(
            state.observe(first + RETRY_DELAY - Duration::from_millis(1), Absent),
            Decision::Wait
        );
        let second = first + RETRY_DELAY;
        assert_eq!(state.observe(second, Absent), Decision::Reboot);
        state.attempted(second);
        assert_eq!(
            state.observe(second + RETRY_DELAY, Absent),
            Decision::Exhausted
        );
        assert_eq!(
            state.observe(second + RETRY_DELAY * 100, Absent),
            Decision::Wait
        );
    }

    #[test]
    fn healthy_scan_restarts_grace_without_replenishing_attempts() {
        let now = Instant::now();
        let mut state = RecoveryState::default();
        state.observe(now, Absent);
        state.attempted(now + DISCOVERY_GRACE);
        state.observe(now + DISCOVERY_GRACE + Duration::from_secs(1), Complete);
        let later = now + RETRY_DELAY * 2;
        assert_eq!(state.observe(later, Absent), Decision::Wait);
        assert_eq!(
            state.observe(later + DISCOVERY_GRACE, Absent),
            Decision::Reboot
        );
        state.attempted(later + DISCOVERY_GRACE);
        assert_eq!(
            state.observe(later + DISCOVERY_GRACE + RETRY_DELAY, Absent),
            Decision::Exhausted
        );
    }

    #[test]
    fn only_sustained_full_recovery_rearms_the_group() {
        let now = Instant::now();
        let mut state = RecoveryState::default();
        state.attempted(now);
        state.attempted(now + RETRY_DELAY);
        let first = now + RETRY_DELAY * 2;
        state.observe(first, Complete);
        state.observe(first + HEALTHY_PERIOD, Partial);
        let later = first + HEALTHY_PERIOD * 2;
        assert_eq!(state.observe(later, Absent), Decision::Wait);
        assert_eq!(
            state.observe(later + DISCOVERY_GRACE, Absent),
            Decision::Exhausted
        );
        let restored = later + RETRY_DELAY;
        state.observe(restored, Complete);
        state.observe(restored + HEALTHY_PERIOD, Complete);
        let next = restored + HEALTHY_PERIOD * 2;
        assert_eq!(state.observe(next, Absent), Decision::Wait);
        assert_eq!(
            state.observe(next + DISCOVERY_GRACE, Absent),
            Decision::Reboot
        );
    }

    #[test]
    fn matching_hubs_require_bus_and_parent_path() {
        assert!(same_hub(&(3, vec![2, 7, 5]), &(3, vec![2, 7, 1])));
        assert!(!same_hub(&(3, vec![2, 7, 5]), &(3, vec![2, 8, 1])));
        assert!(!same_hub(&(3, vec![2, 7, 5]), &(4, vec![2, 7, 1])));
        assert!(!same_hub(&(3, vec![]), &(3, vec![])));
        assert!(!same_hub(&(3, vec![1]), &(3, vec![2])));
    }

    #[test]
    fn matching_includes_only_sibling_screens_on_the_same_hub() {
        let group = flex_group();
        assert!(group.owns_target("hid:1cbe:a018:3-2.7.1"));
        assert!(group.owns_target("hid:1cbe:a018:3-2.7.3"));
        for unrelated in [
            "hid:1cbe:a018:4-2.7.1",
            "hid:1cbe:a018:3-2.8.1",
            "hid:1cbe:a018:3-2.7.1.2",
            "hid:1cbe:a019:3-2.7.1",
            "hid:1cbe:a018:3-2.7.invalid",
            "hid:serial",
        ] {
            assert!(!group.owns_target(unrelated), "{unrelated}");
        }
    }

    #[test]
    fn recovery_blocks_only_the_owner_and_sibling_displays_through_settle() {
        let group = Arc::new(flex_group());
        let mut recovery = LcdGroupRecovery {
            job: Some(Job {
                group: group.clone(),
                stop: Arc::default(),
                worker: std::thread::spawn(|| Ok(true)),
            }),
            settling: None,
            states: HashMap::new(),
            silent_without_group: HashSet::new(),
        };
        let check = |recovery: &LcdGroupRecovery| {
            assert!(recovery.blocks(&group.id));
            assert!(recovery.blocks("hid:1cbe:a018:3-2.7.1"));
            assert!(!recovery.blocks("hid:1cbe:a018:3-2.8.1"));
            assert!(!recovery.blocks("hid:0416:8051:3-2.7.2"));
        };
        check(&recovery);
        recovery.finish_job(false);
        check(&recovery);
        recovery.settling.as_mut().unwrap().1 = Instant::now();
        recovery.poll();
        assert!(!recovery.blocks(&group.id));
        assert!(!recovery.blocks("hid:1cbe:a018:3-2.7.1"));
    }

    #[test]
    fn wireless_group_blocks_its_mapped_usb_companion() {
        let group = Group {
            id: "wireless:fixture".into(),
            owner: Owner::Wireless([0; 6]),
            ..flex_group()
        };
        assert!(group.blocks(&group.id));
        assert!(group.blocks("hid:1a86:2107:3-2.7.5"));
        assert!(!group.blocks("hid:1a86:2107:3-2.8.5"));
        assert!(!group.blocks("hid:43a8:0102:3-2.7.5"));
    }

    #[test]
    fn shutdown_cancels_and_joins_recovery_before_releasing_state() {
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker = std::thread::spawn(move || {
            while !worker_stop.load(Ordering::Acquire) {
                std::thread::park_timeout(Duration::from_millis(1));
            }
            Ok(false)
        });
        let mut recovery = LcdGroupRecovery {
            job: Some(Job {
                group: Arc::new(flex_group()),
                stop: stop.clone(),
                worker,
            }),
            settling: None,
            states: HashMap::new(),
            silent_without_group: HashSet::new(),
        };
        recovery.stop();
        assert!(stop.load(Ordering::Acquire));
        assert!(!recovery.busy());
    }
}
