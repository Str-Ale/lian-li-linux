use lianli_shared::rgb::ThemeLightingMode;
use lianli_shared::theme3d::{LightingPosition, LightingTarget};
use serde::Deserialize;
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

type Color = [u8; 3];
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cue {
    frame: u32,
    left: Color,
    right: Color,
    beam: Option<Beam>,
    scene: Option<[Color; 2]>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Beam {
    x: i16,
    color: Color,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightingTrack {
    version: u8,
    fps: u32,
    frames: u32,
    cues: Vec<Cue>,
}

#[derive(Debug)]
pub struct ThemeLighting {
    pub track: LightingTrack,
    pub targets: Vec<LightingTarget>,
}

impl ThemeLighting {
    pub fn load(folder: &Path, fps: f32, targets: &[LightingTarget]) -> Option<Self> {
        if targets.is_empty() || targets.len() > 32 {
            return None;
        }
        for (i, target) in targets.iter().enumerate() {
            if target.device_id.is_empty()
                || target.device_id.len() > 512
                || target.brightness > 100
                || target.delay_ms.unsigned_abs() > 2000
                || target.rotation >= 45
                || targets[..i]
                    .iter()
                    .any(|other| other.device_id == target.device_id)
            {
                return None;
            }
        }
        Some(Self {
            track: LightingTrack::load(folder, fps)?,
            targets: targets.to_vec(),
        })
    }
}

impl LightingTrack {
    pub fn load(folder: &Path, fps: f32) -> Option<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(folder.join("lighting.json"))
            .ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX_BYTES {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
        Self::parse(&bytes, fps)
    }

    fn parse(bytes: &[u8], fps: f32) -> Option<Self> {
        if bytes.len() as u64 > MAX_BYTES {
            return None;
        }
        let track: Self = serde_json::from_slice(bytes).ok()?;
        if track.version != 1
            || !(1..=30).contains(&track.fps)
            || track.fps as f32 != fps
            || !(2 * track.fps..=3600 * track.fps).contains(&track.frames)
            || !(1..=512).contains(&track.cues.len())
            || track.cues[0].frame != 0
            || track.cues[0].scene.is_none()
        {
            return None;
        }
        let mut last_scene = 0;
        for (i, cue) in track.cues.iter().enumerate() {
            if cue.frame >= track.frames
                || (i > 0 && cue.frame <= track.cues[i - 1].frame)
                || cue
                    .beam
                    .as_ref()
                    .is_some_and(|b| !(-500..=1500).contains(&b.x))
            {
                return None;
            }
            if i > 0 && cue.scene.is_some() {
                if cue.frame - last_scene < 2 * track.fps {
                    return None;
                }
                last_scene = cue.frame;
            }
        }
        (track.frames - last_scene >= 2 * track.fps).then_some(track)
    }

    pub fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.frames as f64 / self.fps as f64)
    }

    pub fn render(
        &self,
        phase: Duration,
        mode: ThemeLightingMode,
        target: &LightingTarget,
        colors: &mut [Color],
    ) {
        let time = phase.as_secs_f64() - f64::from(target.delay_ms) / 1000.;
        let frame = (time * f64::from(self.fps)).rem_euclid(f64::from(self.frames));
        let end = self.cues.partition_point(|c| f64::from(c.frame) <= frame);
        let a = &self.cues[end - 1];
        let b = &self.cues[end % self.cues.len()];
        let next = if end == self.cues.len() {
            self.frames
        } else {
            b.frame
        };
        let mix = ((frame - f64::from(a.frame)) / f64::from(next - a.frame)) as f32;
        let scene = if mode == ThemeLightingMode::FanScenes {
            self.cues[..end].iter().rev().find_map(|cue| cue.scene)
        } else {
            None
        };
        let [left, right] =
            scene.unwrap_or_else(|| [blend(a.left, b.left, mix), blend(a.right, b.right, mix)]);
        let beam = match (&a.beam, &b.beam) {
            (None, None) => None,
            (Some(u), Some(v)) => {
                Some((u.x as f32 + (v.x - u.x) as f32 * mix, u.color, v.color, 1.))
            }
            (Some(u), None) => Some((u.x as f32, u.color, u.color, 1. - mix)),
            (None, Some(v)) => Some((v.x as f32, v.color, v.color, mix)),
        };
        let count = colors.len();
        for (i, color) in colors.iter_mut().enumerate() {
            let x = match mode {
                ThemeLightingMode::Ring => {
                    let t = ((i + usize::from(target.rotation)) % count) as f32 / count as f32;
                    1. - (2. * t - 1.).abs()
                }
                _ if count == 1 => 0.5,
                _ => i as f32 / (count - 1) as f32,
            };
            let x = match target.position {
                LightingPosition::Across => x,
                LightingPosition::Reverse => 1. - x,
                LightingPosition::Left => 0.,
                LightingPosition::Right => 1.,
            };
            let mut rgb = blend(left, right, ((x - 0.32) / 0.36).clamp(0., 1.));
            if let Some((center, from, to, intensity)) = beam.filter(|_| scene.is_none()) {
                let falloff = (1. - (x * 1000. - center).abs() / 245.).max(0.);
                rgb = blend(rgb, blend(from, to, mix), intensity * falloff * falloff);
            }
            *color = rgb
                .map(|v| ((u16::from(v) * u16::from(target.brightness.min(100)) + 50) / 100) as u8);
        }
    }
}

fn blend(a: Color, b: Color, mix: f32) -> Color {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * mix).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = r#"{"version":1,"fps":25,"frames":100,"cues":[
        {"frame":0,"left":[0,0,200],"right":[200,0,0],"scene":[[0,0,180],[180,0,0]]},
        {"frame":25,"left":[0,200,0],"right":[0,0,0],"beam":{"x":500,"color":[255,255,255]}},
        {"frame":50,"left":[0,0,0],"right":[0,0,0],"scene":[[2,2,2],[2,2,2]]}
    ]}"#;

    #[test]
    fn delay_across_wrap_ring_alignment_and_sparse_fan_palette() {
        let track = LightingTrack::parse(DATA.as_bytes(), 25.).unwrap();
        let mut target = LightingTarget {
            device_id: "d".into(),
            brightness: 100,
            delay_ms: 0,
            rotation: 0,
            position: LightingPosition::Across,
        };
        let mut out = [[0; 3]; 4];
        let mut draw = |ms, mode, t: &LightingTarget| {
            track.render(Duration::from_millis(ms), mode, t, &mut out);
            out
        };
        use ThemeLightingMode::*;
        assert_eq!(draw(4000, Ring, &target), draw(0, Ring, &target));
        assert_eq!(draw(0, Ring, &target)[2], [200, 0, 0]);
        assert_eq!(draw(1000, Ring, &target)[1], [255; 3]);
        assert_eq!(draw(1000, FanScenes, &target)[0], [0, 0, 180]);
        target.rotation = 2;
        target.delay_ms = 1000;
        assert_eq!(draw(0, Ring, &target)[0], [100, 0, 0]);
        target.brightness = 50;
        target.delay_ms = -1000;
        target.position = LightingPosition::Reverse;
        assert_eq!(draw(0, FanScenes, &target)[0], [90, 0, 0]);
        assert_eq!(draw(1000, FanScenes, &target)[0], [1; 3]);
    }

    #[test]
    fn invalid_optional_tracks_cannot_drive_output() {
        for bad in [
            DATA.replace("100,", "99,"),
            DATA.replace("25,", "0,"),
            DATA.replace("50,", "25,"),
            DATA.replace("500,", "3000,"),
            DATA.replace("version", "device_id"),
        ] {
            assert!(LightingTrack::parse(bad.as_bytes(), 25.).is_none());
        }
        assert!(LightingTrack::parse(DATA.as_bytes(), 30.).is_none());
        assert!(LightingTrack::parse(&vec![b' '; MAX_BYTES as usize + 1], 25.).is_none());
    }
}
