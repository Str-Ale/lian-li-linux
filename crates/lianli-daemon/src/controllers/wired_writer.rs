use super::cooling::WiredFans;
use super::failure_log::FailureLog;
use lianli_devices::traits::FanDevice;
use parking_lot::{Condvar, Mutex};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};
use std::thread::{self, JoinHandle};
use tracing::{info, warn};

#[derive(Clone, Copy)]
pub(super) enum Write {
    Sync { port: u8, enabled: bool },
    Fans([u8; 4]),
    Port { port: u8, duty: u8 },
    Pump(u8),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Channel {
    Sync(u8),
    Fans,
    Port(u8),
    Pump,
}

impl Write {
    fn channel(self) -> Channel {
        match self {
            Self::Sync { port, .. } => Channel::Sync(port),
            Self::Fans(_) => Channel::Fans,
            Self::Port { port, .. } => Channel::Port(port),
            Self::Pump(_) => Channel::Pump,
        }
    }

    fn operation(self) -> &'static str {
        match self {
            Self::Sync { .. } => "set motherboard sync",
            Self::Fans(_) => "set fan speeds",
            Self::Port { .. } => "set fan speed",
            Self::Pump(_) => "set pump speed",
        }
    }

    fn apply(self, device: &dyn FanDevice) -> Result<(), String> {
        match self {
            Self::Sync { port, enabled } => device.set_mb_rpm_sync(port, enabled),
            Self::Fans(duties) => device.set_fan_speeds(&duties),
            Self::Port { port, duty } => device.set_fan_speed(port, duty),
            Self::Pump(duty) => device.set_pump_speed(duty),
        }
        .map_err(|error| format!("{error:#}"))
    }
}

#[derive(Default)]
struct State {
    pending: VecDeque<(String, Write)>,
    outcomes: HashMap<(String, &'static str), Result<(), String>>,
    closed: bool,
}

type Shared = Arc<(Mutex<State>, Condvar)>;

struct Worker {
    owner: Weak<dyn FanDevice>,
    shared: Shared,
    task: Option<JoinHandle<()>>,
}

impl Worker {
    fn start(device: &Arc<dyn FanDevice>) -> std::io::Result<Self> {
        let owner = Arc::downgrade(device);
        let shared = Shared::default();
        let task = thread::Builder::new()
            .name("wired-fan-write".into())
            .spawn({
                let owner = owner.clone();
                let shared = Arc::clone(&shared);
                move || run(&owner, &shared)
            })?;
        Ok(Self {
            owner,
            shared,
            task: Some(task),
        })
    }

    fn owns(&self, device: &Arc<dyn FanDevice>) -> bool {
        self.owner.ptr_eq(&Arc::downgrade(device))
    }

    fn close(&self) {
        self.shared.0.lock().closed = true;
        self.shared.1.notify_one();
    }

    fn finished(&self) -> bool {
        self.task.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.close();
        if self.task.take().is_some_and(|task| task.join().is_err()) {
            warn!("Wired fan writer panicked");
        }
    }
}

fn run(owner: &Weak<dyn FanDevice>, (state, wake): &(Mutex<State>, Condvar)) {
    loop {
        let (label, write) = {
            let mut state = state.lock();
            loop {
                if state.closed {
                    return;
                }
                if let Some(next) = state.pending.pop_front() {
                    break next;
                }
                wake.wait(&mut state);
            }
        };
        // Holding the device only while writing lets a retired handle release its USB claim.
        let Some(device) = owner.upgrade() else {
            return;
        };
        let result = write.apply(device.as_ref());
        drop(device);
        if let (Write::Sync { enabled: true, .. }, Ok(())) = (write, &result) {
            info!("MB RPM sync enabled for {label}");
        }
        state
            .lock()
            .outcomes
            .insert((label, write.operation()), result);
    }
}

/// Keeps a slow controller from delaying other controllers or the wireless heartbeat.
#[derive(Default)]
pub(super) struct WiredWriter {
    workers: HashMap<String, Worker>,
    retiring: Vec<Worker>,
}

impl WiredWriter {
    pub fn retain(&mut self, wired: &WiredFans) {
        self.retiring.retain(|worker| !worker.finished());
        let stale = self.workers.extract_if(|id, worker| {
            worker.finished() || !wired.get(id).is_some_and(|device| worker.owns(device))
        });
        for (_, worker) in stale {
            worker.close();
            self.retiring.push(worker);
        }
    }

    pub fn report(&self, failures: &mut FailureLog) {
        for worker in self.workers.values() {
            let outcomes = std::mem::take(&mut worker.shared.0.lock().outcomes);
            for ((label, operation), result) in outcomes {
                failures.record(&label, operation, result);
            }
        }
    }

    /// A newer value takes the queue position of one still waiting for the same channel,
    /// so frequent fan updates cannot keep a pump write from being sent.
    pub fn submit(&mut self, id: &str, label: &str, device: &Arc<dyn FanDevice>, write: Write) {
        if !self.workers.contains_key(id) {
            match Worker::start(device) {
                Ok(worker) => {
                    self.workers.insert(id.to_owned(), worker);
                }
                Err(error) => {
                    warn!(%id, %error, "Could not start wired fan writer; writing directly");
                    if let Err(error) = write.apply(device.as_ref()) {
                        warn!(device = %label, %error, "Direct cooling write failed");
                    }
                    return;
                }
            }
        }
        let (state, wake) = &*self.workers[id].shared;
        let next = (label.to_owned(), write);
        let pending = &mut state.lock().pending;
        match pending
            .iter_mut()
            .find(|(_, queued)| queued.channel() == write.channel())
        {
            Some(waiting) => *waiting = next,
            None => pending.push_back(next),
        }
        wake.notify_one();
    }
}

impl Drop for WiredWriter {
    fn drop(&mut self) {
        for worker in self.workers.values().chain(&self.retiring) {
            worker.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    struct Fan {
        started: mpsc::Sender<u8>,
        gate: std::sync::Mutex<mpsc::Receiver<()>>,
    }

    impl FanDevice for Fan {
        fn set_fan_speed(&self, _: u8, _: u8) -> anyhow::Result<()> {
            unreachable!()
        }
        fn set_fan_speeds(&self, duties: &[u8]) -> anyhow::Result<()> {
            self.started.send(duties[0])?;
            let _ = self.gate.lock().unwrap().recv();
            Ok(())
        }
        fn set_pump_speed(&self, duty: u8) -> anyhow::Result<()> {
            self.set_fan_speeds(&[duty])
        }
        fn read_fan_rpm(&self) -> anyhow::Result<Vec<u16>> {
            Ok(Vec::new())
        }
        fn fan_slot_count(&self) -> u8 {
            1
        }
    }

    #[test]
    fn a_slow_controller_still_gets_its_pump_speed_between_fan_updates() {
        let (device, writes, release) = fan();
        let mut writer = WiredWriter::default();
        writer.submit("fan", "fan", &device, Write::Fans([1; 4]));
        let mut order = Vec::new();
        for tick in 2..=5 {
            order.extend(writes.recv_timeout(WAIT));
            writer.submit("fan", "fan", &device, Write::Fans([tick; 4]));
            writer.submit("fan", "fan", &device, Write::Pump(200 + tick));
            let _ = release.send(());
        }
        drop(release);
        drop(writer);
        assert_eq!(order, [1, 2, 203, 4]);
    }

    fn fan() -> (Arc<dyn FanDevice>, mpsc::Receiver<u8>, mpsc::Sender<()>) {
        let (started, writes) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let gate = std::sync::Mutex::new(gate);
        (Arc::new(Fan { started, gate }), writes, release)
    }

    const WAIT: Duration = Duration::from_secs(5);

    #[test]
    fn a_recovered_controller_gets_only_the_latest_duty() {
        let (device, writes, release) = fan();
        let mut writer = WiredWriter::default();
        for duty in [40, 80, 255] {
            writer.submit("fan", "fan", &device, Write::Fans([duty; 4]));
            if duty == 40 {
                assert_eq!(writes.recv_timeout(WAIT), Ok(40));
            }
        }
        release.send(()).unwrap();
        assert_eq!(writes.recv_timeout(WAIT), Ok(255));
        drop(release);
        drop(writer);
        assert!(writes.try_recv().is_err());
    }

    #[test]
    fn a_replacement_is_written_while_the_old_handle_is_still_stuck() {
        let (old, old_writes, old_release) = fan();
        let (new, new_writes, new_release) = fan();
        let mut writer = WiredWriter::default();
        writer.submit("fan", "fan", &old, Write::Fans([40; 4]));
        assert_eq!(old_writes.recv_timeout(WAIT), Ok(40));
        writer.submit("fan", "fan", &old, Write::Fans([50; 4]));
        writer.retain(&WiredFans::from([("fan".into(), Arc::clone(&new))]));
        writer.submit("fan", "fan", &new, Write::Fans([60; 4]));
        assert_eq!(new_writes.recv_timeout(WAIT), Ok(60));
        drop(old_release);
        drop(new_release);
        drop(writer);
        assert!(old_writes.try_recv().is_err());
        assert_eq!(Arc::strong_count(&old), 1);
    }
}
