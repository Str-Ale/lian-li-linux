//! HydroShift II OLED Curve motorised screen (local patch):
//! `GetScreenPosition`, `SetScreenPosition`, `CalibrateScreenPosition`.
//!
//! The protocol was captured from L-Connect 3. Motor 1 tilts the screen
//! (direction 1 goes towards the minimum, 270 steps = 45°). Motor 2 lifts it
//! (direction 1 goes up, about 1771 steps of travel). Moves are relative and
//! the firmware reports no position, so the daemon keeps track of it in
//! `hs2-screen-position.json` next to the config. A move sent while that motor
//! is still running is dropped by the firmware and retried here.
//!
//! The firmware accepts a move at once and never reports when it ends, so a job
//! keeps the screen marked as moving until a generous estimate of that time.
//! The file is absent while a job runs, and stays absent if the job fails or
//! the system suspends, so an interrupted move asks for calibration instead of
//! trusting a position the screen may never have reached.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use lianli_devices::winusb::hs2_oled_led::{screen_motor, Hs2OledLedController};
use lianli_shared::ipc::IpcResponse;
use lianli_shared::ui_message::UiMessage;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::ipc::SharedState;
use crate::service::suspend::ResumeWatch;

const TILT_MOTOR: u8 = 1;
const HEIGHT_MOTOR: u8 = 2;
const TILT_MAX_STEPS: u32 = 270;
const TILT_STEPS_PER_DEGREE: f32 = 6.0;
const TILT_MAX_DEGREES: f32 = TILT_MAX_STEPS as f32 / TILT_STEPS_PER_DEGREE;
const HEIGHT_MAX_STEPS: u32 = 1771;
/// Height L-Connect 3 moves to after calibrating.
const HEIGHT_DEFAULT_STEPS: u32 = 980;
/// Calibration overdrives each motor into its end stop.
const TILT_HOME_STEPS: u32 = 315;
const HEIGHT_HOME_STEPS: u32 = 1800;
const SPEED_MOVE: u8 = 1;
const SPEED_CALIBRATE: u8 = 2;
/// Lower bounds on the step rates from the L-Connect 3 capture: 1681 steps at
/// speed 1 finished within 6.2 s, and 1800 steps at speed 2 within 8.6 s.
const MOVE_STEPS_PER_SECOND: u64 = 270;
const CALIBRATE_STEPS_PER_SECOND: u64 = 200;
const TRAVEL_MARGIN: Duration = Duration::from_millis(500);
const BUSY_RETRY: Duration = Duration::from_millis(500);
const BUSY_TIMEOUT: Duration = Duration::from_secs(25);
const POSITION_FILE: &str = "hs2-screen-position.json";
const BUSY: &str = "The screen is already moving";

static MOVING: AtomicBool = AtomicBool::new(false);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Exclusive use of the screen motors, released when dropped.
struct Claim;

impl Claim {
    fn take() -> Option<Self> {
        (!MOVING.swap(true, Ordering::AcqRel)).then_some(Self)
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        MOVING.store(false, Ordering::Release);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Position {
    tilt_steps: u32,
    height_steps: u32,
}

impl Position {
    fn in_range(&self) -> bool {
        self.tilt_steps <= TILT_MAX_STEPS && self.height_steps <= HEIGHT_MAX_STEPS
    }
}

const CALIBRATED: Position = Position {
    tilt_steps: 0,
    height_steps: HEIGHT_DEFAULT_STEPS,
};

/// One relative motor command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Move {
    motor: u8,
    dir: u8,
    steps: u32,
    speed: u8,
}

fn angle_to_steps(degrees: f32) -> u32 {
    (degrees.clamp(0.0, TILT_MAX_DEGREES) * TILT_STEPS_PER_DEGREE).round() as u32
}

fn percent_to_steps(percent: f32) -> u32 {
    (percent.clamp(0.0, 100.0) / 100.0 * HEIGHT_MAX_STEPS as f32).round() as u32
}

fn steps_to_percent(steps: u32) -> f32 {
    (steps as f32 / HEIGHT_MAX_STEPS as f32 * 1000.0).round() / 10.0
}

/// Relative moves that take the screen from `from` to `to`.
fn plan(from: Position, to: Position) -> Vec<Move> {
    let axis = |motor, current: u32, target: u32, increase_dir, decrease_dir| {
        (current != target).then(|| Move {
            motor,
            dir: if target > current {
                increase_dir
            } else {
                decrease_dir
            },
            steps: current.abs_diff(target),
            speed: SPEED_MOVE,
        })
    };
    // Tilt: dir 2 raises the angle. Height: dir 1 goes up.
    [
        axis(TILT_MOTOR, from.tilt_steps, to.tilt_steps, 2, 1),
        axis(HEIGHT_MOTOR, from.height_steps, to.height_steps, 1, 2),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn calibration_moves() -> [Move; 3] {
    [
        Move {
            motor: TILT_MOTOR,
            dir: 1,
            steps: TILT_HOME_STEPS,
            speed: SPEED_CALIBRATE,
        },
        Move {
            motor: HEIGHT_MOTOR,
            dir: 2,
            steps: HEIGHT_HOME_STEPS,
            speed: SPEED_CALIBRATE,
        },
        Move {
            motor: HEIGHT_MOTOR,
            dir: 1,
            steps: HEIGHT_DEFAULT_STEPS,
            speed: SPEED_CALIBRATE,
        },
    ]
}

/// Upper estimate of how long a move runs once the firmware has accepted it.
fn travel_time(mv: Move) -> Duration {
    let steps_per_second = match mv.speed {
        SPEED_MOVE => MOVE_STEPS_PER_SECOND,
        _ => CALIBRATE_STEPS_PER_SECOND,
    };
    Duration::from_millis((u64::from(mv.steps) * 1000).div_ceil(steps_per_second)) + TRAVEL_MARGIN
}

/// When each motor should have stopped. The motors run concurrently, and a
/// motor accepts a move only after finishing its previous one, so an accepted
/// move replaces that motor's estimate. A move that may not have been accepted
/// can only extend it, because the motor may still be running the previous one.
#[derive(Default)]
struct Travel(Vec<(u8, Instant)>);

impl Travel {
    fn accepted(&mut self, mv: Move, at: Instant) {
        self.0.retain(|&(motor, _)| motor != mv.motor);
        self.0.push((mv.motor, at + travel_time(mv)));
    }

    fn possibly_accepted(&mut self, mv: Move, at: Instant) {
        let end = at + travel_time(mv);
        match self.0.iter_mut().find(|(motor, _)| *motor == mv.motor) {
            Some((_, current)) => *current = (*current).max(end),
            None => self.0.push((mv.motor, end)),
        }
    }

    fn end(&self) -> Option<Instant> {
        self.0.iter().map(|&(_, end)| end).max()
    }
}

fn position_path(state: &SharedState) -> PathBuf {
    state.lock().config_path.with_file_name(POSITION_FILE)
}

fn load(path: &Path) -> Option<Position> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok().filter(Position::in_range)
}

/// Removes the stored position and syncs its directory, so that a crash or a
/// power cut while the screen moves cannot bring back a position it has left.
fn forget(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).context("Clearing the screen position")
        }
        _ => {
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            std::fs::File::open(parent)
                .and_then(|directory| directory.sync_all())
                .context("Clearing the screen position")
        }
    }
}

fn save(path: &Path, position: Position) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&position)?)
        .and_then(|()| std::fs::rename(&tmp, path))
        .context("Saving the screen position")
}

/// Every reply said the motor was busy, so the firmware dropped the move.
#[derive(Debug)]
struct StayedBusy(u8);

impl std::fmt::Display for StayedBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Screen motor {} stayed busy for {}s",
            self.0,
            BUSY_TIMEOUT.as_secs()
        )
    }
}

impl std::error::Error for StayedBusy {}

/// Sends one move, resending while the firmware reports that motor busy.
fn send(ctrl: &Hs2OledLedController, mv: Move) -> Result<()> {
    let deadline = Instant::now() + BUSY_TIMEOUT;
    loop {
        let busy = ctrl.set_motor(mv.motor, mv.dir, mv.steps, mv.speed)?;
        if busy == 0 {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(StayedBusy(mv.motor).into());
        }
        thread::sleep(BUSY_RETRY);
    }
}

/// Sends `moves` until one fails and returns when the screen should stop,
/// along with the failure. Unless its motor stayed busy, a failed move may
/// have reached the firmware, so it counts as running from when it failed.
fn send_moves(
    moves: &[Move],
    mut send_one: impl FnMut(Move) -> Result<()>,
) -> (Option<Instant>, Result<()>) {
    let mut travel = Travel::default();
    let sent = moves.iter().try_for_each(|&mv| {
        let result = send_one(mv);
        match &result {
            Ok(()) => travel.accepted(mv, Instant::now()),
            Err(e) if e.is::<StayedBusy>() => {}
            Err(_) => travel.possibly_accepted(mv, Instant::now()),
        }
        result
    });
    (travel.end(), sent)
}

/// Sends `moves`, then sleeps until the screen should have stopped. It sleeps
/// after a failed send too, because the moves sent before it keep running and
/// the failed one may have started.
fn drive(ctrl: Arc<Hs2OledLedController>, moves: &[Move]) -> Result<()> {
    let (end, sent) = send_moves(moves, |mv| send(&ctrl, mv));
    // The sleep must not keep the device open.
    drop(ctrl);
    if let Some(end) = end {
        thread::sleep(end.saturating_duration_since(Instant::now()));
    }
    sent
}

/// Moves the screen with `drive` and stores `target` once `drive` returns.
/// Until then the stored position is unknown, and a failure or a suspend
/// leaves it unknown.
fn track(path: &Path, target: Position, drive: impl FnOnce() -> Result<()>) -> Result<()> {
    let mut resume = ResumeWatch::new();
    forget(path)?;
    let moved = drive();
    ensure!(
        !resume.resumed(),
        "The system suspended while the screen was moving, so its position is unknown"
    );
    moved?;
    save(path, target)
}

fn error(message: impl Into<String>) -> IpcResponse {
    let message = message.into();
    IpcResponse::error_ui(
        message.clone(),
        UiMessage::new("daemon.screenMotor.failed").param("error", message),
    )
}

fn find(device_id: Option<String>) -> Result<(String, Arc<Hs2OledLedController>), IpcResponse> {
    screen_motor(device_id.as_deref()).ok_or_else(|| {
        error(match device_id {
            Some(id) => format!("No HydroShift II OLED Curve LED device {id}"),
            None => "No single HydroShift II OLED Curve LED device is connected".to_string(),
        })
    })
}

fn set_last_error(message: Option<String>) {
    *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = message;
}

/// Runs `job` on a worker thread that keeps `claim` until the job ends.
fn spawn(
    label: &'static str,
    claim: Claim,
    job: impl FnOnce() -> Result<()> + Send + 'static,
) -> Result<(), IpcResponse> {
    set_last_error(None);
    // Not joined: an unfinished job leaves the position unknown, so the daemon
    // may exit while one runs.
    thread::Builder::new()
        .name("screen-motor".to_string())
        .spawn(move || {
            if let Err(e) = job() {
                warn!("HS2 screen {label} failed: {e:#}");
                set_last_error(Some(format!("{e:#}")));
            }
            drop(claim);
        })
        .map(|_detached| ())
        .map_err(|e| error(format!("Could not start the screen {label}: {e}")))
}

fn describe(device_id: &str, path: &Path) -> serde_json::Value {
    // A job forgets the position before it moves and stores the result and any
    // error before it releases its claim, so a read that overlaps either step
    // reports moving.
    let moving = MOVING.load(Ordering::Acquire);
    let position = load(path);
    let last_error = LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let moving = moving || MOVING.load(Ordering::Acquire);
    serde_json::json!({
        "device_id": device_id,
        "calibrated": position.is_some(),
        "moving": moving,
        "angle": position.map(|p| p.tilt_steps as f32 / TILT_STEPS_PER_DEGREE),
        "height": position.map(|p| steps_to_percent(p.height_steps)),
        "tilt_steps": position.map(|p| p.tilt_steps),
        "height_steps": position.map(|p| p.height_steps),
        "angle_max": TILT_MAX_DEGREES,
        "last_error": last_error,
    })
}

pub fn get_position(state: &SharedState, device_id: Option<String>) -> IpcResponse {
    match find(device_id) {
        Ok((id, _)) => IpcResponse::ok(describe(&id, &position_path(state))),
        Err(response) => response,
    }
}

pub fn calibrate(state: &SharedState, device_id: Option<String>) -> IpcResponse {
    let (id, ctrl) = match find(device_id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let path = position_path(state);
    let Some(claim) = Claim::take() else {
        return error(BUSY);
    };
    let job = move || {
        track(&path, CALIBRATED, || drive(ctrl, &calibration_moves()))?;
        info!("HS2 screen calibrated");
        Ok(())
    };
    match spawn("calibration", claim, job) {
        Ok(()) => IpcResponse::ok(serde_json::json!({ "accepted": true, "device_id": id })),
        Err(response) => response,
    }
}

pub fn set_position(
    state: &SharedState,
    device_id: Option<String>,
    angle: Option<f32>,
    height: Option<f32>,
) -> IpcResponse {
    if angle.is_none() && height.is_none() {
        return error("Give an angle and/or a height");
    }
    if angle.is_some_and(|v| !v.is_finite()) || height.is_some_and(|v| !v.is_finite()) {
        return error("Angle and height must be numbers");
    }
    let (id, ctrl) = match find(device_id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let path = position_path(state);
    let Some(claim) = Claim::take() else {
        return error(BUSY);
    };
    let Some(current) = load(&path) else {
        return error("The screen position is unknown: run calibration first");
    };
    let target = Position {
        tilt_steps: angle.map_or(current.tilt_steps, angle_to_steps),
        height_steps: height.map_or(current.height_steps, percent_to_steps),
    };
    let moves = plan(current, target);
    let started = if moves.is_empty() {
        set_last_error(None);
        Ok(())
    } else {
        spawn("move", claim, move || {
            track(&path, target, || drive(ctrl, &moves))
        })
    };
    match started {
        Ok(()) => IpcResponse::ok(serde_json::json!({
            "accepted": true,
            "device_id": id,
            "angle": target.tilt_steps as f32 / TILT_STEPS_PER_DEGREE,
            "height": steps_to_percent(target.height_steps),
        })),
        Err(response) => response,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_and_clamps_user_units() {
        assert_eq!(angle_to_steps(0.0), 0);
        assert_eq!(angle_to_steps(5.0), 30);
        assert_eq!(angle_to_steps(45.0), 270);
        assert_eq!(angle_to_steps(90.0), 270);
        assert_eq!(angle_to_steps(-3.0), 0);
        assert_eq!(percent_to_steps(100.0), HEIGHT_MAX_STEPS);
        assert_eq!(percent_to_steps(150.0), HEIGHT_MAX_STEPS);
        assert_eq!(percent_to_steps(0.0), 0);
        assert_eq!(steps_to_percent(HEIGHT_DEFAULT_STEPS), 55.3);
    }

    #[test]
    fn plans_moves_in_the_captured_directions() {
        let home = Position {
            tilt_steps: 0,
            height_steps: HEIGHT_DEFAULT_STEPS,
        };
        // Matches L-Connect 3: angle max = tilt dir 2 x270, height max = dir 1 x791.
        let top = Position {
            tilt_steps: 270,
            height_steps: HEIGHT_MAX_STEPS,
        };
        assert_eq!(
            plan(home, top),
            [
                Move {
                    motor: 1,
                    dir: 2,
                    steps: 270,
                    speed: 1
                },
                Move {
                    motor: 2,
                    dir: 1,
                    steps: 791,
                    speed: 1
                },
            ]
        );
        assert_eq!(
            plan(top, home),
            [
                Move {
                    motor: 1,
                    dir: 1,
                    steps: 270,
                    speed: 1
                },
                Move {
                    motor: 2,
                    dir: 2,
                    steps: 791,
                    speed: 1
                },
            ]
        );
        assert!(plan(home, home).is_empty());
    }

    #[test]
    fn calibration_matches_l_connect() {
        let bytes: Vec<[u8; 3]> = calibration_moves()
            .iter()
            .map(|m| [m.motor, m.dir, m.speed])
            .collect();
        assert_eq!(bytes, [[1, 1, 2], [2, 2, 2], [2, 1, 2]]);
        assert_eq!(
            calibration_moves().map(|m| m.steps),
            [TILT_HOME_STEPS, HEIGHT_HOME_STEPS, HEIGHT_DEFAULT_STEPS]
        );
    }

    #[test]
    fn loads_saved_positions_and_treats_out_of_range_ones_as_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(POSITION_FILE);
        let load_text = |text: &str| {
            std::fs::write(&path, text).unwrap();
            load(&path)
        };
        let load_steps = |tilt: i64, height: i64| {
            load_text(&format!(
                r#"{{"tilt_steps": {tilt}, "height_steps": {height}}}"#
            ))
        };
        assert_eq!(load(&path), None);
        assert_eq!(
            load_text("{\n  \"tilt_steps\": 0,\n  \"height_steps\": 980\n}"),
            Some(Position {
                tilt_steps: 0,
                height_steps: HEIGHT_DEFAULT_STEPS
            })
        );
        assert_eq!(
            load_steps(270, 1771),
            Some(Position {
                tilt_steps: TILT_MAX_STEPS,
                height_steps: HEIGHT_MAX_STEPS
            })
        );
        assert_eq!(load_steps(271, 0), None);
        assert_eq!(load_steps(0, 1772), None);
        assert_eq!(load_steps(0, 9800), None);
        assert_eq!(load_steps(-1, 0), None);
        assert_eq!(load_text("{\"tilt_steps\": 0"), None);
    }

    #[test]
    fn the_screen_claim_is_exclusive_until_dropped() {
        let claim = Claim::take().expect("the screen is free");
        assert!(Claim::take().is_none());
        drop(claim);
        assert!(Claim::take().is_some());
    }

    #[test]
    fn travel_estimates_outlast_the_captured_moves() {
        let ms = Duration::from_millis;
        let height = |steps, speed| Move {
            motor: HEIGHT_MOTOR,
            dir: 2,
            steps,
            speed,
        };
        // The longest these moves can have taken in the capture.
        assert!(travel_time(height(1681, SPEED_MOVE)) > ms(6_223));
        assert!(travel_time(height(HEIGHT_HOME_STEPS, SPEED_CALIBRATE)) > ms(8_625));
        assert_eq!(travel_time(height(0, SPEED_MOVE)), TRAVEL_MARGIN);
        assert_eq!(travel_time(height(1, SPEED_MOVE)), ms(504));
        assert_eq!(travel_time(height(270, SPEED_MOVE)), ms(1_500));
        assert_eq!(travel_time(height(200, SPEED_CALIBRATE)), ms(1_500));
    }

    #[test]
    fn each_motor_stops_after_its_last_accepted_move() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let [tilt_home, height_home, height_default] = calibration_moves();

        let mut travel = Travel::default();
        assert_eq!(travel.end(), None);
        travel.accepted(tilt_home, at(0));
        travel.accepted(height_home, at(500));
        assert_eq!(travel.end(), Some(at(500) + travel_time(height_home)));
        travel.accepted(height_default, at(8_600));
        assert_eq!(travel.end(), Some(at(8_600) + travel_time(height_default)));

        let mut travel = Travel::default();
        let nudge = Move {
            steps: 10,
            ..height_default
        };
        travel.accepted(height_home, at(0));
        travel.accepted(nudge, at(6_600));
        assert_eq!(travel.end(), Some(at(6_600) + travel_time(nudge)));
    }

    #[test]
    fn a_move_that_may_not_have_started_only_extends_its_motor_estimate() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let [tilt_home, height_home, height_default] = calibration_moves();

        let mut travel = Travel::default();
        travel.possibly_accepted(tilt_home, at(0));
        assert_eq!(travel.end(), Some(at(0) + travel_time(tilt_home)));

        let mut travel = Travel::default();
        travel.accepted(height_home, at(0));
        travel.possibly_accepted(height_default, at(100));
        assert_eq!(travel.end(), Some(at(0) + travel_time(height_home)));
        travel.possibly_accepted(height_default, at(8_600));
        assert_eq!(travel.end(), Some(at(8_600) + travel_time(height_default)));
    }

    #[test]
    fn a_failed_send_counts_as_moving_unless_the_motor_stayed_busy() {
        let [tilt_home, height_home, height_default] = calibration_moves();
        let lost_reply = || anyhow::anyhow!("SetMotor reply lost");
        let stayed_busy = || anyhow::Error::from(StayedBusy(HEIGHT_MOTOR));
        let failing = |failed: Move, error: fn() -> anyhow::Error| {
            move |mv: Move| if mv == failed { Err(error()) } else { Ok(()) }
        };
        let ends_after = |end: Option<Instant>, started: Instant, travel: Duration| {
            end.is_some_and(|end| started + travel <= end && end <= Instant::now() + travel)
        };

        let started = Instant::now();
        let (end, sent) = send_moves(&[height_default], failing(height_default, lost_reply));
        assert_eq!(sent.unwrap_err().to_string(), "SetMotor reply lost");
        assert!(ends_after(end, started, travel_time(height_default)));

        let (end, sent) = send_moves(&[height_default], failing(height_default, stayed_busy));
        assert_eq!(
            sent.unwrap_err().to_string(),
            "Screen motor 2 stayed busy for 25s"
        );
        assert_eq!(end, None);

        let started = Instant::now();
        let (end, _) = send_moves(
            &[tilt_home, height_default],
            failing(height_default, stayed_busy),
        );
        assert!(ends_after(end, started, travel_time(tilt_home)));

        // The last calibration move fails just after the homing move started.
        // Whether or not the firmware took it, the height motor runs at least
        // until the homing move ends.
        let started = Instant::now();
        let (end, _) = send_moves(&calibration_moves(), failing(height_default, lost_reply));
        assert!(ends_after(end, started, travel_time(height_home)));
    }

    #[test]
    fn a_job_leaves_the_position_unknown_until_it_stores_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(POSITION_FILE);
        let origin = Position {
            tilt_steps: 30,
            height_steps: HEIGHT_DEFAULT_STEPS,
        };
        let target = Position {
            tilt_steps: TILT_MAX_STEPS,
            height_steps: HEIGHT_MAX_STEPS,
        };
        save(&path, origin).unwrap();

        track(&path, target, || {
            assert!(!path.exists(), "moved while the old position was stored");
            Ok(())
        })
        .unwrap();
        assert_eq!(load(&path), Some(target));

        let failed = track(&path, origin, || {
            anyhow::bail!("Screen motor 2 stayed busy")
        });
        assert_eq!(
            failed.unwrap_err().to_string(),
            "Screen motor 2 stayed busy"
        );
        assert_eq!(load(&path), None);

        std::fs::create_dir(&path).unwrap();
        let refused = track(&path, target, || {
            panic!("moved without clearing the position")
        });
        assert_eq!(
            refused.unwrap_err().to_string(),
            "Clearing the screen position"
        );
    }
}
