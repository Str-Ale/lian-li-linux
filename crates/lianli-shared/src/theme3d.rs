use crate::config::LcdConfig;
use crate::media::{MediaType, SensorSourceConfig};
use crate::sensors::SensorCategory;
use anyhow::{bail, ensure, Context, Result};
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
    pub theme: String,
    #[serde(default)]
    pub slots: Vec<Theme3dSlotConfig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lighting: Vec<LightingTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensor_mask: Option<Theme3dSensorMask>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Theme3dSensorMask {
    pub x: u8,
    pub y: u8,
    pub slots: Vec<Theme3dSlotConfig>,
}

impl Theme3dSensorMask {
    pub fn is_valid(&self) -> bool {
        self.x <= 100
            && self.y <= 100
            && (1..=MAX_SLOTS).contains(&self.slots.len())
            && self.slots.iter().all(|slot| {
                slot.metric.as_deref().and_then(metric_unit).is_some()
                    && !matches!(slot.source, Some(SensorSourceConfig::Command { .. }))
                    && slot
                        .bar_max
                        .is_none_or(|max| (0.0..=1_000_000.0).contains(&max))
            })
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Theme3dVideoSettings {
    pub theme: String,
    #[serde(default)]
    pub slots: Vec<Theme3dSlotConfig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lighting: Vec<LightingTarget>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Theme3dPreset<T> {
    pub name: String,
    pub value: T,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Theme3dPreferences {
    pub videos: Vec<Theme3dVideoSettings>,
    pub lighting_presets: Vec<Theme3dPreset<Vec<LightingTarget>>>,
    pub mask_presets: Vec<Theme3dPreset<Theme3dSensorMask>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_mask: Option<Theme3dSensorMask>,
    pub resume_mask: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightingPosition {
    #[default]
    Across,
    Reverse,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightingTarget {
    pub device_id: String,
    pub brightness: u8,
    #[serde(default)]
    pub position: LightingPosition,
    #[serde(default)]
    pub delay_ms: i16,
    #[serde(default)]
    pub rotation: u8,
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
    #[serde(default)]
    pub has_lighting: bool,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme3dLibrary {
    pub folder: PathBuf,
    pub themes: Vec<Theme3dSummary>,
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
    ensure!(
        manifest.hide_ranges.len() <= 4,
        "Too many hidden frame ranges"
    );
    ensure!(
        manifest.hide_ranges.iter().all(|[start, end]| start <= end),
        "Invalid hidden frame range"
    );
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

/// The 3D theme library a daemon reads: `3d-themes` beside its config file.
pub fn library_folder(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(THEME3D_DIR_NAME)
}

/// Finds the manifest of a 3D theme entry: the theme's folder in the library
/// first, then the theme.json beside the entry's video.
pub fn resolve_manifest(
    library: &Path,
    settings: &Theme3dSettings,
    video: Option<&Path>,
) -> Result<PathBuf> {
    let in_library = is_bare_file_name(&settings.theme)
        .then(|| library.join(&settings.theme).join("theme.json"));
    let beside_video = video.map(|path| path.with_file_name("theme.json"));
    if let Some(found) = in_library
        .into_iter()
        .chain(beside_video)
        .find(|path| path.is_file())
    {
        return Ok(found);
    }
    if settings.theme.is_empty() {
        bail!("The 3D theme entry names no theme. Choose the theme again");
    }
    let folder = library.display().to_string();
    bail!(
        "3D theme '{}' is not in the theme library {folder}. Import it with: hs2-3d-import --source <L-Connect hydroshift-ii-oled-curve folder> --dest {}",
        settings.theme,
        shell_quote(&folder)
    )
}

/// Quotes like the GUI's import command, so the command can be pasted into a shell.
fn shell_quote(value: &str) -> String {
    let plain = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
    if plain {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

/// Rewrites a pre-release `"type": "theme3d"` entry, whose path named the
/// theme.json, into the video entry that daemons without 3D themes can load.
pub(crate) fn migrate_legacy_entry(lcd: &mut LcdConfig) {
    if lcd.media_type != MediaType::Theme3d {
        return;
    }
    let manifest = lcd
        .path
        .as_deref()
        .and_then(|path| load_manifest(path).ok());
    let (theme, video) = match manifest {
        Some(manifest) => (manifest.id, manifest.video_mp4),
        None => {
            let folder = lcd
                .path
                .as_deref()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .and_then(|name| name.to_str());
            (
                folder.unwrap_or_default().to_owned(),
                "video.mp4".to_owned(),
            )
        }
    };
    lcd.media_type = MediaType::Video;
    lcd.path = lcd.path.take().map(|path| path.with_file_name(video));
    lcd.theme3d.get_or_insert_with(Default::default).theme = theme;
}

/// Loading a config migrates its entries. Entries from elsewhere, such as an
/// IPC client, need this before they are stored.
pub fn migrate_legacy_lcds(lcds: &mut [LcdConfig]) {
    lcds.iter_mut().for_each(migrate_legacy_entry);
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
    fn manifest_checks_hidden_frame_ranges() {
        for (ranges, valid) in [
            ("[0,0],[2,2],[3,4],[5,6]", true),
            ("[1,2],[3,4],[5,6],[7,8],[9,10]", false),
            ("[2,1]", false),
        ] {
            let dir = tempdir_with("theme.json", &MANIFEST.replace("[150,308]", ranges));
            assert_eq!(load_manifest(&dir.path().join("theme.json")).is_ok(), valid);
        }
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
    fn theme3d_entries_round_trip_and_only_video_entries_play_them() {
        let old: LcdConfig =
            serde_json::from_str(r#"{"index":0,"type":"color","rgb":[1,2,3]}"#).unwrap();
        assert!(old.theme3d.is_none());
        assert!(serde_json::to_value(&old).unwrap().get("theme3d").is_none());

        let json = serde_json::json!({
            "index": 0,
            "type": "video",
            "path": "/x/3D9tech/video.mp4",
            "theme3d": {"theme": "3D9tech", "slots": [{"metric": "CPUTEMP", "source": null, "bar_max": null}]}
        });
        let mut cfg: LcdConfig = serde_json::from_value(json).unwrap();
        let legacy = serde_json::to_value(&cfg).unwrap();
        assert!(legacy.get("theme3d_preferences").is_none());
        assert!(legacy["theme3d"].get("sensor_mask").is_none());
        let settings = cfg.theme3d_settings().unwrap();
        assert_eq!(settings.theme, "3D9tech");
        assert_eq!(settings.slots[0].metric.as_deref(), Some("CPUTEMP"));
        assert!(settings.slots[0].source.is_none() && settings.slots[0].bar_max.is_none());
        let reparsed: LcdConfig =
            serde_json::from_value(serde_json::to_value(&cfg).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(&reparsed).unwrap(),
            serde_json::to_value(&cfg).unwrap()
        );
        assert!(cfg.validate_settings().is_ok());

        cfg.media_type = MediaType::Image;
        assert!(cfg.theme3d_settings().is_none());

        let legacy: LcdConfig = serde_json::from_value(serde_json::json!({
            "index": 0, "type": "theme3d", "path": "/x/theme.json", "theme3d": {"slots": []}
        }))
        .unwrap();
        assert_eq!(legacy.theme3d.as_ref().unwrap().theme, "");
        assert!(legacy.theme3d_settings().is_none());
    }

    #[test]
    fn dormant_video_and_named_presets_round_trip_without_becoming_active() {
        let lights = serde_json::json!([{
            "device_id":"ring","brightness":100,"position":"reverse","delay_ms":-350,"rotation":2
        }]);
        let mask = serde_json::json!({"x":20,"y":100,"slots":[{
            "metric":"CPUFAN","source":{"type":"aio_pump","device_id":"pump"},"bar_max":3000.0
        }]});
        let prefs = serde_json::json!({
            "videos":[{"theme":"night","slots":[],"lighting":lights}],
            "lighting_presets":[{"name":"Dim","value":lights}],
            "mask_presets":[{"name":"Speed","value":mask}],
            "resume_mask":false
        });
        let cfg: LcdConfig = serde_json::from_value(serde_json::json!({
            "index":0,"type":"video","path":"day.mp4","theme3d":{"theme":"day","sensor_mask":mask},
            "theme3d_preferences":prefs
        }))
        .unwrap();
        cfg.validate_settings().unwrap();
        let saved = serde_json::to_value(&cfg).unwrap();
        assert_eq!(saved["theme3d_preferences"], prefs);
        assert_eq!(saved["theme3d"]["sensor_mask"], mask);
        assert!(cfg.theme3d_settings().unwrap().lighting.is_empty());
    }

    #[test]
    fn masks_require_bounded_positions_and_known_non_command_readings() {
        let mut mask: Theme3dSensorMask = serde_json::from_value(serde_json::json!({
            "x":0,"y":100,"slots":[{"metric":"CPUTEMP"}]
        }))
        .unwrap();
        assert!(mask.is_valid());
        mask.x = 101;
        assert!(!mask.is_valid());
        mask.x = 50;
        mask.slots[0].source = Some(SensorSourceConfig::Command { cmd: "test".into() });
        assert!(!mask.is_valid());
        mask.slots[0].source = None;
        mask.slots[0].metric = Some("unknown".into());
        assert!(!mask.is_valid());
        mask.slots[0].metric = Some("GPULOAD".into());
        mask.slots = vec![mask.slots[0].clone(); 5];
        assert!(!mask.is_valid());
        mask.slots.clear();
        assert!(!mask.is_valid());
    }

    #[test]
    fn manifest_resolution_prefers_the_library_then_the_video_folder() {
        let library = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        for root in [library.path(), elsewhere.path()] {
            std::fs::create_dir(root.join("3D9tech")).unwrap();
            std::fs::write(root.join("3D9tech/theme.json"), MANIFEST).unwrap();
        }
        let settings = |theme: &str| Theme3dSettings {
            theme: theme.into(),
            ..Default::default()
        };
        let copied_video = elsewhere.path().join("3D9tech/video.mp4");
        let resolve = |theme: &str, video: Option<&Path>| {
            resolve_manifest(library.path(), &settings(theme), video)
        };

        assert_eq!(
            resolve("3D9tech", Some(&copied_video)).unwrap(),
            library.path().join("3D9tech/theme.json")
        );
        assert_eq!(
            resolve("3D1Wave", Some(&copied_video)).unwrap(),
            elsewhere.path().join("3D9tech/theme.json")
        );
        let sibling = elsewhere.path().file_name().unwrap().to_str().unwrap();
        let absolute = elsewhere.path().join("3D9tech");
        for escaping in [
            format!("../{sibling}/3D9tech"),
            absolute.display().to_string(),
        ] {
            assert!(resolve(&escaping, None).is_err(), "{escaping}");
        }

        let error = resolve("3D1Wave", Some(Path::new("/nowhere/video.mp4")))
            .unwrap_err()
            .to_string();
        assert!(error.contains("'3D1Wave'"), "{error}");
        assert!(
            error.contains(
                "hs2-3d-import --source <L-Connect hydroshift-ii-oled-curve folder> --dest "
            ),
            "{error}"
        );
    }

    #[test]
    fn a_missing_theme_names_an_import_command_that_works_in_a_shell() {
        let settings = Theme3dSettings {
            theme: "3D1Wave".into(),
            ..Default::default()
        };
        for (library, dest) in [
            ("/var/lib/lianli/3d-themes", "/var/lib/lianli/3d-themes"),
            (
                "/home/a b/.config/lianli/3d-themes",
                "'/home/a b/.config/lianli/3d-themes'",
            ),
            ("/home/o'neil/3d-themes", r"'/home/o'\''neil/3d-themes'"),
        ] {
            let error = resolve_manifest(Path::new(library), &settings, None)
                .unwrap_err()
                .to_string();
            assert_eq!(
                error,
                format!(
                    "3D theme '3D1Wave' is not in the theme library {library}. Import it with: \
                     hs2-3d-import --source <L-Connect hydroshift-ii-oled-curve folder> --dest {dest}"
                )
            );
        }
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
