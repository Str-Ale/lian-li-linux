use super::{State, WiredRenderer};
use lianli_devices::traits::{RgbDevice, RgbFrameDelivery};
use lianli_devices::winusb::lcd::H264FileEvent;
use lianli_media::theme_lighting::ThemeLighting;
use lianli_shared::rgb::{RgbRenderFamily, ThemeLightingMode};
use parking_lot::{Condvar, Mutex};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

type Shared = (Mutex<State>, Condvar);
pub(in crate::controllers::rgb) const INTERVAL: Duration =
    Duration::from_millis(lianli_media::rgb::FRAME_INTERVAL_MS as u64);
const LOST_PROGRESS: Duration = Duration::from_secs(2);

pub(in crate::controllers::rgb) fn mode(device: &dyn RgbDevice) -> Option<ThemeLightingMode> {
    if device.rf_owned() {
        return None;
    }
    if device.supports_theme_scenes() {
        return Some(ThemeLightingMode::FanScenes);
    }
    if device.software_frame_delivery() != Some(RgbFrameDelivery::Streaming) {
        return None;
    }
    Some(
        if device
            .software_render_profile()
            .is_some_and(|p| p.family == RgbRenderFamily::HydroShiftIIOled)
        {
            ThemeLightingMode::Ring
        } else {
            ThemeLightingMode::Strip
        },
    )
}

struct PhaseClock {
    period: f64,
    anchor: Instant,
    correction: f64,
    latest: Option<Instant>,
}

impl PhaseClock {
    fn new(period: Duration, now: Instant) -> Self {
        Self {
            period: period.as_secs_f64(),
            anchor: now,
            correction: 0.,
            latest: None,
        }
    }

    fn update(&mut self, event: H264FileEvent, now: Instant) {
        use H264FileEvent::*;
        match event {
            Hold => self.latest = None,
            Chunk => {
                if self.live(now) {
                    self.latest = Some(now);
                }
            }
            Start | Loop => {
                let error = now.duration_since(self.anchor).as_secs_f64() - self.period;
                // Preserve phase across small transport jitter, then slew at most 5%.
                self.correction =
                    if event == Loop && self.live(now) && error.abs() <= self.window() * 0.05 {
                        error
                    } else {
                        0.
                    };
                self.anchor = now;
                self.latest = Some(now);
            }
        }
    }

    fn window(&self) -> f64 {
        (self.period * 0.75).min(5.)
    }

    fn live(&self, now: Instant) -> bool {
        self.latest
            .is_some_and(|last| now.duration_since(last) < LOST_PROGRESS)
    }

    fn phase(&self, now: Instant) -> Option<Duration> {
        let elapsed = now.duration_since(self.anchor).as_secs_f64();
        if !self.live(now) || elapsed > self.period + LOST_PROGRESS.as_secs_f64() {
            return None;
        }
        let offset = self.correction * (1. - elapsed / self.window()).max(0.);
        Some(Duration::from_secs_f64(
            (elapsed + offset).rem_euclid(self.period),
        ))
    }
}

struct Session {
    lighting: Arc<ThemeLighting>,
    clock: PhaseClock,
    stop: Arc<AtomicBool>,
}

#[derive(Clone, Default)]
pub(crate) struct ThemeOutput(Weak<Shared>);

pub(crate) struct FileFollower {
    output: ThemeOutput,
    index: usize,
    stop: Arc<AtomicBool>,
}

impl ThemeOutput {
    pub(crate) fn follow(
        &self,
        index: usize,
        lighting: Arc<ThemeLighting>,
        stop: Arc<AtomicBool>,
    ) -> FileFollower {
        if let Some(shared) = self.0.upgrade() {
            let mut state = shared.0.lock();
            if !state.stopped && !stop.load(Ordering::Acquire) {
                let clock = PhaseClock::new(lighting.track.duration(), Instant::now());
                state.lighting.sources.insert(
                    index,
                    Session {
                        lighting,
                        clock,
                        stop: stop.clone(),
                    },
                );
                state.wake_lighting();
                shared.1.notify_all();
            }
        }
        FileFollower {
            output: self.clone(),
            index,
            stop,
        }
    }
}

impl FileFollower {
    pub(crate) fn progress(&self, event: H264FileEvent) {
        let Some(shared) = self.output.0.upgrade() else {
            return;
        };
        let mut state = if event == H264FileEvent::Chunk {
            let Some(state) = shared.0.try_lock() else {
                return;
            };
            state
        } else {
            shared.0.lock()
        };
        let Some(session) = state.lighting.sources.get_mut(&self.index) else {
            return;
        };
        if !Arc::ptr_eq(&session.stop, &self.stop) || self.stop.load(Ordering::Acquire) {
            return;
        }
        let now = Instant::now();
        let idle = session.clock.phase(now).is_none();
        session.clock.update(event, now);
        if event != H264FileEvent::Chunk && (idle || event != H264FileEvent::Loop) {
            state.wake_lighting();
            shared.1.notify_all();
        }
    }
}

impl Drop for FileFollower {
    fn drop(&mut self) {
        let Some(shared) = self.output.0.upgrade() else {
            return;
        };
        let mut state = shared.0.lock();
        if state
            .lighting
            .sources
            .get(&self.index)
            .is_some_and(|s| Arc::ptr_eq(&s.stop, &self.stop))
        {
            state.lighting.sources.remove(&self.index);
            state.wake_lighting();
            shared.1.notify_all();
        }
    }
}

#[derive(Default)]
pub(super) struct Lighting {
    sources: BTreeMap<usize, Session>,
    streams: HashMap<String, ThemeLightingMode>,
    groups: HashMap<String, Group>,
}

struct Group {
    device: Arc<dyn RgbDevice>,
    cancel: Arc<AtomicBool>,
    count: usize,
    next: Option<Instant>,
    last: Option<Vec<[u8; 3]>>,
    failures: u32,
}

impl Drop for Group {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl State {
    fn wake_lighting(&mut self) {
        let now = Instant::now();
        for (id, p) in &mut self.devices {
            if p.failures == 0
                && (!p.theme_colors.is_empty() || self.lighting.streams.contains_key(id))
            {
                p.next = Some(now);
            }
        }
        for group in self
            .lighting
            .groups
            .values_mut()
            .filter(|g| g.failures == 0)
        {
            group.next = Some(now);
        }
    }
}

fn draw(
    sources: &BTreeMap<usize, Session>,
    id: &str,
    mode: ThemeLightingMode,
    now: Instant,
    count: usize,
    colors: &mut Vec<[u8; 3]>,
) -> bool {
    for session in sources.values() {
        if session.stop.load(Ordering::Acquire) {
            continue;
        }
        let Some(phase) = session.clock.phase(now) else {
            continue;
        };
        let Some(target) = session.lighting.targets.iter().find(|t| t.device_id == id) else {
            continue;
        };
        colors.resize(count, [0; 3]);
        session.lighting.track.render(phase, mode, target, colors);
        return true;
    }
    false
}

impl Lighting {
    pub(super) fn frame(
        &self,
        id: &str,
        now: Instant,
        count: usize,
        colors: &mut Vec<[u8; 3]>,
    ) -> bool {
        self.streams
            .get(id)
            .is_some_and(|&mode| draw(&self.sources, id, mode, now, count, colors))
    }

    pub(super) fn clear(&mut self) {
        self.groups.clear();
        self.streams.clear();
    }

    pub(super) fn remove(&mut self, id: &str) {
        self.groups.remove(id);
        self.streams.remove(id);
    }
}

impl WiredRenderer {
    pub(in crate::controllers::rgb) fn theme_output(&self) -> ThemeOutput {
        ThemeOutput(Arc::downgrade(&self.shared))
    }

    pub(in crate::controllers::rgb) fn configure_lighting(
        &mut self,
        targets: HashMap<String, Arc<dyn RgbDevice>>,
    ) {
        let mut groups = HashMap::new();
        let mut streams = HashMap::new();
        for (id, device) in targets {
            match mode(device.as_ref()) {
                Some(ThemeLightingMode::FanScenes) => {
                    let count = device.zone_info().len();
                    if count > 0 {
                        groups.insert(
                            id,
                            Group {
                                device,
                                count,
                                cancel: Arc::default(),
                                next: None,
                                last: None,
                                failures: 0,
                            },
                        );
                    }
                }
                Some(mode) => {
                    streams.insert(id, mode);
                }
                None => {}
            }
        }
        let mut state = self.shared.0.lock();
        if state.stopped {
            return;
        }
        if self.groups.is_none() && !groups.is_empty() {
            let shared = self.shared.clone();
            match std::thread::Builder::new()
                .name("rgb-theme-scenes".into())
                .spawn(move || run_groups(shared))
            {
                Ok(worker) => self.groups = Some(worker),
                Err(err) => {
                    tracing::warn!("Could not start theme fan scenes: {err}");
                    groups.clear();
                }
            }
        }
        let old = &mut state.lighting;
        for (id, group) in &mut groups {
            if let Some(prior) = old.groups.remove(id) {
                if Arc::ptr_eq(&prior.device, &group.device) && group.count == prior.count {
                    *group = prior;
                }
            }
        }
        old.groups = groups;
        old.streams = streams;
        if !old.sources.is_empty() {
            state.wake_lighting();
            self.shared.1.notify_all();
        }
    }
}

// A native hub commit takes several delayed reports. Keep it off both the video and
// streaming LED threads. Each pass samples the current scene, never a backlog.
pub(super) fn run_groups(shared: Arc<Shared>) {
    let mut colors = Vec::new();
    loop {
        let (id, device, cancel, scene) = {
            let mut state = shared.0.lock();
            loop {
                if state.stopped {
                    return;
                }
                let now = Instant::now();
                let Lighting {
                    sources, groups, ..
                } = &mut state.lighting;
                let Some((id, group)) = groups
                    .iter_mut()
                    .filter(|(_, g)| g.next.is_some())
                    .min_by_key(|(_, g)| g.next)
                else {
                    shared.1.wait(&mut state);
                    continue;
                };
                let due = group.next.unwrap();
                if due > now {
                    shared.1.wait_for(&mut state, due - now);
                    continue;
                }
                let scene = draw(
                    sources,
                    id,
                    ThemeLightingMode::FanScenes,
                    now,
                    group.count,
                    &mut colors,
                );
                group.next = scene.then_some(now + Duration::from_millis(100));
                if group.failures == 0 && group.last.as_ref() == scene.then_some(&colors) {
                    continue;
                }
                break (
                    id.clone(),
                    group.device.clone(),
                    group.cancel.clone(),
                    scene,
                );
            }
        };
        let result = device.set_theme_scene(scene.then_some(colors.as_slice()), &cancel);
        let mut state = shared.0.lock();
        if let Some(group) = state
            .lighting
            .groups
            .get_mut(&id)
            .filter(|g| Arc::ptr_eq(&g.cancel, &cancel))
        {
            match result {
                Ok(()) => {
                    group.last = scene.then(|| colors.clone());
                    group.failures = 0;
                }
                Err(error) => {
                    if group.failures == 0 {
                        tracing::warn!("Theme fan scene failed; retrying: {error}");
                    }
                    group.failures = (group.failures + 1).min(10);
                    group.next =
                        Some(Instant::now() + Duration::from_secs(u64::from(group.failures)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use H264FileEvent::*;

    #[test]
    fn small_errors_slew_in_both_directions_and_large_errors_reanchor() {
        for error in [-120i64, 120, 800] {
            let start = Instant::now();
            let period = Duration::from_secs(50);
            let mut clock = PhaseClock::new(period, start);
            assert_eq!(clock.phase(start), None);
            clock.update(Start, start);
            for second in 1..50 {
                clock.update(Chunk, start + Duration::from_secs(second));
            }
            let wrap = start + Duration::from_millis((50_000 + error) as u64);
            clock.update(Loop, wrap);
            let expected = if error.abs() > 250 {
                0
            } else {
                error.rem_euclid(50_000)
            };
            assert_eq!(clock.phase(wrap).unwrap().as_millis(), expected as u128);
            let mut last = clock.phase(wrap).unwrap();
            for i in 1..=50 {
                let t = wrap + Duration::from_millis(i * 100);
                clock.update(Chunk, t);
                let next = clock.phase(t).unwrap();
                let step = (next + period - last).as_millis() % 50_000;
                assert!((95..=105).contains(&step));
                last = next;
            }
            assert_eq!(last, Duration::from_secs(5));
        }
    }

    #[test]
    fn loop_jitter_does_not_accumulate_over_eight_hours() {
        let mut start = Instant::now();
        let mut clock = PhaseClock::new(Duration::from_secs(50), start);
        clock.update(Start, start);
        for pass in 0..576 {
            for second in 1..50 {
                let t = start + Duration::from_secs(second);
                clock.update(Chunk, t);
                if second == 30 {
                    assert_eq!(clock.phase(t), Some(Duration::from_secs(30)));
                }
            }
            start += Duration::from_millis([50_033, 50_107, 49_920, 49_940][pass % 4]);
            clock.update(Loop, start);
        }
    }

    #[test]
    fn holds_and_lost_progress_require_a_new_anchor() {
        let now = Instant::now();
        let mut clock = PhaseClock::new(Duration::from_secs(50), now);
        clock.update(Start, now);
        clock.update(Hold, now);
        assert_eq!(clock.phase(now), None);
        clock.update(Start, now);
        let stalled = now + LOST_PROGRESS;
        clock.update(Chunk, stalled);
        assert_eq!(clock.phase(stalled), None);
        clock.update(Loop, stalled);
        assert_eq!(clock.phase(stalled), Some(Duration::ZERO));
    }
}
