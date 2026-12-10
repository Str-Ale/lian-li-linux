//! Configs written by this build must still load in v1.3.5. Its `MediaType`
//! has no 3D theme variant, and an unknown type fails the whole file.

use lianli_shared::config::{AppConfig, LcdConfig};
use lianli_shared::profile::DeviceProfile;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ReleasedMediaType {
    Image,
    Video,
    Color,
    Gif,
    Sensor,
    Doublegauge,
    Cooler,
    Custom,
}

#[derive(Debug, Deserialize)]
struct ReleasedLcd {
    #[serde(rename = "type")]
    media_type: ReleasedMediaType,
    path: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct ReleasedConfig {
    lcds: Vec<ReleasedLcd>,
}

fn released(config: &AppConfig) -> ReleasedConfig {
    serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap()
}

fn load(json: serde_json::Value, path: &Path) -> AppConfig {
    AppConfig::from_reader(json.to_string().as_bytes(), path)
        .unwrap()
        .0
}

#[test]
fn theme3d_entry_reads_as_a_video_in_the_released_schema() {
    let entry: LcdConfig = serde_json::from_value(json!({
        "index": 0, "type": "video", "path": "/library/3D9tech/video.mp4",
        "theme3d": {"theme": "3D9tech", "slots": [{"metric": "CPUTEMP", "source": null, "bar_max": null}]}
    }))
    .unwrap();
    let written = json!({"lcds": [entry]});
    let config: ReleasedConfig = serde_json::from_value(written).unwrap();
    let lcd = &config.lcds[0];
    assert_eq!(lcd.media_type, ReleasedMediaType::Video);
    assert!(lcd.path.as_ref().unwrap().ends_with("video.mp4"));
}

#[test]
fn legacy_theme3d_entry_migrates_to_the_video_beside_its_manifest() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("themes/imported-copy");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("theme.json"),
        r#"{"version":1,"id":"3D9tech","name":"3D9tech","fps":25.0,"video":"video.h264",
            "video_mp4":"clip.mp4","preview":"preview.jpg","labels":[],"units":[],"slots":[]}"#,
    )
    .unwrap();
    std::fs::write(folder.join("clip.mp4"), b"").unwrap();
    let legacy = json!({"lcds": [{
        "index": 0, "type": "theme3d", "path": "themes/imported-copy/theme.json",
        "theme3d": {"slots": [{"metric": "CPUTEMP", "source": null, "bar_max": 90.0}]}
    }]});
    assert!(serde_json::from_value::<ReleasedConfig>(legacy.clone()).is_err());

    let config = load(legacy, &root.path().join("config.json"));
    let lcd = &config.lcds[0];
    assert_eq!(lcd.path.as_deref(), Some(folder.join("clip.mp4").as_path()));
    let settings = lcd.theme3d_settings().unwrap();
    assert_eq!(settings.theme, "3D9tech");
    assert_eq!(settings.slots[0].metric.as_deref(), Some("CPUTEMP"));
    assert_eq!(settings.slots[0].bar_max, Some(90.0));

    let reloaded = released(&config);
    assert_eq!(reloaded.lcds[0].media_type, ReleasedMediaType::Video);
    assert_eq!(reloaded.lcds[0].path, lcd.path);
}

#[test]
fn legacy_entry_without_a_readable_manifest_uses_its_folder_name() {
    let config = load(
        json!({"lcds": [{"index": 0, "type": "theme3d", "path": "/gone/3D5explode/theme.json"}]}),
        Path::new("/state/config.json"),
    );
    let lcd = &config.lcds[0];
    assert_eq!(
        lcd.path.as_deref(),
        Some(Path::new("/gone/3D5explode/video.mp4"))
    );
    let settings = lcd.theme3d_settings().unwrap();
    assert_eq!(settings.theme, "3D5explode");
    assert!(settings.slots.is_empty());
    assert_eq!(
        released(&config).lcds[0].media_type,
        ReleasedMediaType::Video
    );
}

#[test]
fn applying_a_profile_saved_with_a_legacy_entry_stores_a_video_entry() {
    let profile: DeviceProfile = serde_json::from_value(json!({
        "name": "Saved", "device_id": "hs2",
        "lcds": [{
            "serial": "hs2", "type": "theme3d", "path": "/gone/3D5explode/theme.json",
            "theme3d": {"slots": [{"metric": "GPUTEMP", "source": null, "bar_max": null}]}
        }]
    }))
    .unwrap();
    let mut config = AppConfig::default();
    profile.apply_to_config(&mut config);
    let lcd = &config.lcds[0];
    assert_eq!(
        lcd.path.as_deref(),
        Some(Path::new("/gone/3D5explode/video.mp4"))
    );
    let settings = lcd.theme3d_settings().unwrap();
    assert_eq!(settings.theme, "3D5explode");
    assert_eq!(settings.slots[0].metric.as_deref(), Some("GPUTEMP"));
    assert_eq!(
        released(&config).lcds[0].media_type,
        ReleasedMediaType::Video
    );
}
