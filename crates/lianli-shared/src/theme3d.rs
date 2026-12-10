use crate::media::SensorSourceConfig;
use crate::sensors::SensorCategory;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const THEME3D_DIR_NAME: &str = "3d-themes";

const PANEL_WIDTH: i32 = 1080;
const PANEL_HEIGHT: i32 = 2288;
const MANIFEST_VERSION: u32 = 1;
const MAX_SLOTS: usize = 4;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Theme3dManifest {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub fps: f32,
    pub video: String,
    pub video_mp4: String,
    pub preview: String,
    #[serde(default)]
    pub hide_ranges: Vec<[u32; 2]>,
    pub labels: Vec<String>,
    pub units: Vec<String>,
    pub slots: Vec<Theme3dSlotLayout>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Theme3dSlotLayout {
    pub metric: String,
    pub label_center: [i32; 2],
    pub value_center: [i32; 2],
    pub unit_center: [i32; 2],
    #[serde(default)]
    pub bar: Option<Theme3dBar>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Theme3dBar {
    pub rect: [i32; 4],
    pub from: [u8; 3],
    pub to: [u8; 3],
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Theme3dSettings {
    #[serde(default)]
    pub slots: Vec<Theme3dSlotConfig>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Theme3dSlotConfig {
    pub metric: Option<String>,
    pub source: Option<SensorSourceConfig>,
    pub bar_max: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Theme3dUnit {
    Percent,
    Celsius,
    Rpm,
    Watt,
    Volt,
    Ghz,
    Gb,
    Speed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme3dSummary {
    pub theme_json: PathBuf,
    pub id: String,
    pub name: String,
    pub labels: Vec<String>,
    pub slots: Vec<Theme3dSlotSummary>,
    pub video_mp4: PathBuf,
    pub preview_jpeg_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme3dSlotSummary {
    pub metric: String,
    pub has_bar: bool,
}

const METRICS: &[(&str, Theme3dUnit, Option<SensorCategory>)] = &[
    (
        "CPULOAD",
        Theme3dUnit::Percent,
        Some(SensorCategory::CpuUsage),
    ),
    (
        "GPULOAD",
        Theme3dUnit::Percent,
        Some(SensorCategory::GpuUsage),
    ),
    (
        "RAMLOAD",
        Theme3dUnit::Percent,
        Some(SensorCategory::MemUsage),
    ),
    ("DRVLOAD", Theme3dUnit::Percent, None),
    (
        "CPUTEMP",
        Theme3dUnit::Celsius,
        Some(SensorCategory::CpuTemp),
    ),
    (
        "GPUTEMP",
        Theme3dUnit::Celsius,
        Some(SensorCategory::GpuTemp),
    ),
    ("HDDTEMP", Theme3dUnit::Celsius, None),
    ("CPUFAN", Theme3dUnit::Rpm, None),
    ("GPUFAN", Theme3dUnit::Rpm, None),
    ("PUMPLIANLI", Theme3dUnit::Rpm, None),
    ("CPUPWR", Theme3dUnit::Watt, None),
    ("GPUPWR", Theme3dUnit::Watt, None),
    ("CPUVOLTAGE", Theme3dUnit::Volt, None),
    ("GPUVOLTAGE", Theme3dUnit::Volt, None),
    ("CPUCLOCK_G", Theme3dUnit::Ghz, None),
    (
        "GPUCLOCK_G",
        Theme3dUnit::Ghz,
        Some(SensorCategory::GpuClockCore),
    ),
    ("RAM_GB", Theme3dUnit::Gb, Some(SensorCategory::MemUsed)),
    (
        "UPSPEED",
        Theme3dUnit::Speed,
        Some(SensorCategory::NetworkTx),
    ),
    (
        "DOWNDSPEED",
        Theme3dUnit::Speed,
        Some(SensorCategory::NetworkRx),
    ),
];

fn metric_entry(
    metric: &str,
) -> Option<&'static (&'static str, Theme3dUnit, Option<SensorCategory>)> {
    METRICS.iter().find(|(name, _, _)| *name == metric)
}

pub fn metric_unit(metric: &str) -> Option<Theme3dUnit> {
    metric_entry(metric).map(|(_, unit, _)| *unit)
}

pub fn metric_category(metric: &str) -> Option<SensorCategory> {
    metric_entry(metric).and_then(|(_, _, category)| *category)
}

fn centre_in_panel(centre: [i32; 2]) -> bool {
    (0..PANEL_WIDTH).contains(&centre[0]) && (0..PANEL_HEIGHT).contains(&centre[1])
}

fn rect_in_panel(rect: [i32; 4]) -> bool {
    let [x, y, w, h] = rect;
    w > 0
        && h > 0
        && x >= 0
        && y >= 0
        && x.checked_add(w).is_some_and(|right| right <= PANEL_WIDTH)
        && y.checked_add(h)
            .is_some_and(|bottom| bottom <= PANEL_HEIGHT)
}

fn is_bare_file_name(name: &str) -> bool {
    let mut components = Path::new(name).components();
    matches!(
        (components.next(), components.next()),
        (Some(std::path::Component::Normal(_)), None)
    )
}

fn validate_manifest(manifest: &Theme3dManifest) -> Result<()> {
    for (field, value) in [
        ("video", &manifest.video),
        ("video_mp4", &manifest.video_mp4),
        ("preview", &manifest.preview),
    ] {
        if !is_bare_file_name(value) {
            bail!("manifest '{field}' must be a bare file name, got '{value}'");
        }
    }
    if manifest.version != MANIFEST_VERSION {
        bail!(
            "unsupported 3D theme manifest version {} (expected {MANIFEST_VERSION})",
            manifest.version
        );
    }
    if manifest.slots.len() > MAX_SLOTS {
        bail!(
            "3D theme has {} slots, at most {MAX_SLOTS} are supported",
            manifest.slots.len()
        );
    }
    for slot in &manifest.slots {
        for (what, centre) in [
            ("label", slot.label_center),
            ("value", slot.value_center),
            ("unit", slot.unit_center),
        ] {
            if !centre_in_panel(centre) {
                bail!(
                    "slot '{}' {what} centre {centre:?} is outside the {PANEL_WIDTH}x{PANEL_HEIGHT} panel",
                    slot.metric
                );
            }
        }
        if let Some(bar) = &slot.bar {
            if !rect_in_panel(bar.rect) {
                bail!(
                    "slot '{}' bar {:?} is outside the panel",
                    slot.metric,
                    bar.rect
                );
            }
        }
    }
    Ok(())
}

pub fn load_manifest(theme_json: &Path) -> Result<Theme3dManifest> {
    let bytes =
        std::fs::read(theme_json).with_context(|| format!("reading {}", theme_json.display()))?;
    let manifest: Theme3dManifest = serde_json::from_slice(&bytes)
        .with_context(|| format!("parsing {}", theme_json.display()))?;
    validate_manifest(&manifest).with_context(|| format!("validating {}", theme_json.display()))?;
    Ok(manifest)
}

pub fn list_themes(themes_dir: &Path) -> Vec<(PathBuf, Theme3dManifest)> {
    let Ok(entries) = std::fs::read_dir(themes_dir) else {
        return Vec::new();
    };
    let mut themes: Vec<(PathBuf, Theme3dManifest)> = entries
        .filter_map(|entry| {
            let folder = entry.ok()?.path();
            let manifest = load_manifest(&folder.join("theme.json")).ok()?;
            Some((folder, manifest))
        })
        .collect();
    themes.sort_by(|a, b| a.1.name.cmp(&b.1.name).then_with(|| a.0.cmp(&b.0)));
    themes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LcdConfig;
    use crate::media::MediaType;

    const MANIFEST: &str = r#"{"version":1,"id":"3D9tech","name":"3D9tech","fps":25.0,"video":"video.h264",
      "video_mp4":"video.mp4","preview":"preview.jpg","hide_ranges":[[150,308]],
      "labels":["CPULOAD","CPUTEMP"],"units":["PERCENT","C"],
      "slots":[{"metric":"CPULOAD","label_center":[940,349],"value_center":[860,349],"unit_center":[770,349]}]}"#;

    fn tempdir_with(file: &str, contents: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(file), contents).unwrap();
        dir
    }

    #[test]
    fn manifest_round_trips_and_rejects_bad_version() {
        let m: Theme3dManifest = serde_json::from_str(MANIFEST).unwrap();
        assert_eq!(m.slots[0].bar, None);
        assert_eq!(m.hide_ranges, vec![[150, 308]]);
        let again: Theme3dManifest =
            serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(again, m);

        let ok = tempdir_with("theme.json", MANIFEST);
        assert_eq!(load_manifest(&ok.path().join("theme.json")).unwrap(), m);
        let bad = tempdir_with(
            "theme.json",
            &MANIFEST.replace("\"version\":1", "\"version\":2"),
        );
        assert!(load_manifest(&bad.path().join("theme.json")).is_err());
    }

    #[test]
    fn manifest_rejects_centres_off_the_panel() {
        let bad = tempdir_with(
            "theme.json",
            &MANIFEST.replace("\"value_center\":[860,349]", "\"value_center\":[1200,10]"),
        );
        assert!(load_manifest(&bad.path().join("theme.json")).is_err());
    }

    #[test]
    fn manifest_validates_bar_rect_and_slot_count() {
        let with_bar = |rect: &str| {
            MANIFEST.replace(
                "\"unit_center\":[770,349]}",
                &format!("\"unit_center\":[770,349],\"bar\":{{\"rect\":{rect},\"from\":[0,0,0],\"to\":[255,255,255]}}}}"),
            )
        };
        let ok = tempdir_with("theme.json", &with_bar("[100,100,50,400]"));
        assert!(
            load_manifest(&ok.path().join("theme.json")).unwrap().slots[0]
                .bar
                .is_some()
        );
        let off = tempdir_with("theme.json", &with_bar("[1060,100,50,400]"));
        assert!(load_manifest(&off.path().join("theme.json")).is_err());

        let slot =
            r#"{"metric":"CPULOAD","label_center":[1,1],"value_center":[1,1],"unit_center":[1,1]}"#;
        for (count, valid) in [(0, true), (4, true), (5, false)] {
            let slots = vec![slot; count].join(",");
            let json = format!(
                r#"{{"version":1,"id":"x","name":"x","fps":25.0,"video":"v","video_mp4":"m","preview":"p","labels":[],"units":[],"slots":[{slots}]}}"#
            );
            let dir = tempdir_with("theme.json", &json);
            assert_eq!(
                load_manifest(&dir.path().join("theme.json")).is_ok(),
                valid,
                "{count} slots"
            );
        }
    }

    #[test]
    fn manifest_rejects_file_names_that_leave_the_theme_folder() {
        for field in ["video", "video_mp4", "preview"] {
            for bad in ["/etc/x", "../x", "sub/x", "", "."] {
                let json = serde_json::from_str::<serde_json::Value>(MANIFEST)
                    .map(|mut value| {
                        value[field] = bad.into();
                        value.to_string()
                    })
                    .unwrap();
                let dir = tempdir_with("theme.json", &json);
                assert!(
                    load_manifest(&dir.path().join("theme.json")).is_err(),
                    "{field}={bad:?}"
                );
            }
        }
    }

    #[test]
    fn metric_table_maps_units_and_categories() {
        assert_eq!(metric_unit("UPSPEED"), Some(Theme3dUnit::Speed));
        assert_eq!(metric_unit("CPUCLOCK_G"), Some(Theme3dUnit::Ghz));
        assert_eq!(metric_category("CPUTEMP"), Some(SensorCategory::CpuTemp));
        assert_eq!(metric_category("CPUFAN"), None);
        assert_eq!(metric_unit("NOPE"), None);
    }

    #[test]
    fn old_lcd_config_loads_and_theme3d_round_trips() {
        let old: LcdConfig =
            serde_json::from_str(r#"{"index":0,"type":"color","rgb":[1,2,3]}"#).unwrap();
        assert!(old.theme3d.is_none());
        assert!(serde_json::to_value(&old).unwrap().get("theme3d").is_none());

        let json = serde_json::json!({
            "index": 0,
            "type": "theme3d",
            "path": "/x/theme.json",
            "theme3d": {"slots": [{"metric": "CPUTEMP", "source": null, "bar_max": null}]}
        });
        let cfg: LcdConfig = serde_json::from_value(json).unwrap();
        assert_eq!(cfg.media_type, MediaType::Theme3d);
        let slots = &cfg.theme3d.as_ref().unwrap().slots;
        assert_eq!(slots[0].metric.as_deref(), Some("CPUTEMP"));
        assert!(slots[0].source.is_none() && slots[0].bar_max.is_none());
        let reparsed: LcdConfig =
            serde_json::from_value(serde_json::to_value(&cfg).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(&reparsed).unwrap(),
            serde_json::to_value(&cfg).unwrap()
        );
        assert!(cfg.validate_settings().is_ok());
    }

    #[test]
    fn list_themes_skips_broken_and_sorts_by_name() {
        let root = tempfile::tempdir().unwrap();
        for (folder, contents) in [
            (
                "b",
                MANIFEST.replace("\"name\":\"3D9tech\"", "\"name\":\"B\""),
            ),
            (
                "a",
                MANIFEST.replace("\"name\":\"3D9tech\"", "\"name\":\"A\""),
            ),
            ("c", "garbage".to_string()),
        ] {
            std::fs::create_dir(root.path().join(folder)).unwrap();
            std::fs::write(root.path().join(folder).join("theme.json"), contents).unwrap();
        }
        let themes = list_themes(root.path());
        let listed: Vec<_> = themes
            .iter()
            .map(|(dir, m)| (dir.clone(), m.name.as_str()))
            .collect();
        assert_eq!(
            listed,
            vec![(root.path().join("a"), "A"), (root.path().join("b"), "B")]
        );
        assert!(list_themes(&root.path().join("missing")).is_empty());
    }
}
