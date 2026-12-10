//! HydroShift II OLED Curve motorised screen (local patch):
//! `GetScreenPosition`, `SetScreenPosition`, `CalibrateScreenPosition`.
//!
//! The protocol was captured from L-Connect 3. Motor 1 tilts the screen
//! (direction 1 goes towards the minimum, 270 steps = 45°). Motor 2 lifts it
//! (direction 1 goes up, about 1771 steps of travel). Moves are relative and
//! the firmware reports no position, so the daemon keeps track of it in
//! `hs2-screen-position.json` next to the config. A move sent while that motor
//! is still running is dropped by the firmware and retried here.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use lianli_devices::winusb::hs2_oled_led::{screen_motor, Hs2OledLedController};
use lianli_shared::ipc::IpcResponse;
use lianli_shared::ui_message::UiMessage;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::ipc::SharedState;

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

fn position_path(state: &SharedState) -> PathBuf {
    state.lock().config_path.with_file_name(POSITION_FILE)
}

fn load(path: &Path) -> Option<Position> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok().filter(Position::in_range)
}

fn save(path: &Path, position: Option<Position>) -> Result<()> {
    let Some(position) = position else {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    };
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&position)?)?;
    std::fs::rename(&tmp, path).context("Saving screen position")?;
    Ok(())
}

/// Sends one move, resending while the firmware reports that motor busy.
fn send(ctrl: &Hs2OledLedController, mv: Move) -> Result<()> {
    let deadline = Instant::now() + BUSY_TIMEOUT;
    loop {
        let busy = ctrl.set_motor(mv.motor, mv.dir, mv.steps, mv.speed)?;
        if busy == 0 {
            return Ok(());
        }
        ensure!(
            Instant::now() < deadline,
            "Screen motor {} stayed busy for {}s",
            mv.motor,
            BUSY_TIMEOUT.as_secs()
        );
        thread::sleep(BUSY_RETRY);
    }
}

fn error(message: impl Into<String>) -> IpcResponse {
    let message = message.into();
    IpcResponse::error_ui(
        message.clone(),
        UiMessage::new("daemon.screenMotor.failed").param("error", message),
    )
}

fn find(
    device_id: Option<String>,
) -> Result<(String, std::sync::Arc<Hs2OledLedController>), IpcResponse> {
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

fn describe(device_id: &str, position: Option<Position>) -> serde_json::Value {
    serde_json::json!({
        "device_id": device_id,
        "calibrated": position.is_some(),
        "moving": MOVING.load(Ordering::Acquire),
        "angle": position.map(|p| p.tilt_steps as f32 / TILT_STEPS_PER_DEGREE),
        "height": position.map(|p| steps_to_percent(p.height_steps)),
        "tilt_steps": position.map(|p| p.tilt_steps),
        "height_steps": position.map(|p| p.height_steps),
        "angle_max": TILT_MAX_DEGREES,
        "last_error": LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone(),
    })
}

pub fn get_position(state: &SharedState, device_id: Option<String>) -> IpcResponse {
    match find(device_id) {
        Ok((id, _)) => IpcResponse::ok(describe(&id, load(&position_path(state)))),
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
        // Unknown until the last move is accepted.
        save(&path, None)?;
        for mv in calibration_moves() {
            send(&ctrl, mv)?;
        }
        save(
            &path,
            Some(Position {
                tilt_steps: 0,
                height_steps: HEIGHT_DEFAULT_STEPS,
            }),
        )?;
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
    let job = move || {
        let mut position = current;
        for mv in plan(current, target) {
            send(&ctrl, mv)?;
            if mv.motor == TILT_MOTOR {
                position.tilt_steps = target.tilt_steps;
            } else {
                position.height_steps = target.height_steps;
            }
            save(&path, Some(position))?;
        }
        Ok(())
    };
    match spawn("move", claim, job) {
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
}
