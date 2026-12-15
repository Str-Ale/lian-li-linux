import type {
  LcdConfig, LightingTarget, Theme3dPreferences, Theme3dSensorMask, Theme3dSlotConfig, Theme3dSummary,
} from "@/types";
import { metricLabelKey } from "./theme3dMetrics";

export function preferences(entry: LcdConfig): Theme3dPreferences {
  return (entry.theme3d_preferences ??= { videos: [], mask_presets: [], lighting_presets: [], resume_mask: false });
}

function slot(metric: string | null): Theme3dSlotConfig {
  return { metric, source: null, bar_max: null };
}

// Keep only inactive videos here so clearing a selection also clears its saved targets.
function rememberVideo(entry: LcdConfig) {
  const active = entry.theme3d;
  if (!active?.theme) return;
  const { theme, slots, lighting } = active;
  const custom = lighting?.length || slots.some((s) => s.metric || s.source || s.bar_max != null);
  if (!custom && !entry.theme3d_preferences) return;
  const prefs = preferences(entry);
  prefs.videos = prefs.videos.filter((video) => video.theme !== theme);
  if (custom) prefs.videos.push({ theme, slots, lighting });
}

export function leaveThemeMode(entry: LcdConfig) {
  rememberVideo(entry);
  const mask = entry.theme3d?.sensor_mask;
  if (mask) {
    const prefs = preferences(entry);
    prefs.saved_mask = mask;
    prefs.resume_mask = true;
  }
}

export function enterThemeMode(entry: LcdConfig) {
  entry.theme3d = { theme: "", slots: [] };
  const prefs = entry.theme3d_preferences;
  if (prefs?.resume_mask) {
    if (prefs.saved_mask && validMask(prefs.saved_mask)) entry.theme3d.sensor_mask = prefs.saved_mask;
    prefs.resume_mask = false;
    delete prefs.saved_mask;
  }
}

export function selectVideo(entry: LcdConfig, theme: Theme3dSummary, remember: boolean): boolean {
  const active = entry.theme3d;
  if (theme.id === active?.theme) {
    if (entry.path === theme.video_mp4) return false;
  } else {
    if (remember) rememberVideo(entry);
    const prefs = remember ? entry.theme3d_preferences : undefined;
    const index = prefs?.videos.findIndex((video) => video.theme === theme.id) ?? -1;
    const saved = index < 0 ? undefined : prefs?.videos.splice(index, 1)[0];
    entry.theme3d = {
      theme: theme.id,
      slots: theme.slots.map((_, i) => {
        const s = saved?.slots[i];
        return s && s.source?.type !== "command" && (s.metric == null || theme.labels.includes(s.metric))
          ? s : slot(null);
      }),
      lighting: saved?.lighting,
      sensor_mask: active?.sensor_mask,
    };
  }
  entry.path = theme.video_mp4;
  return true;
}

const defaults = ["CPUTEMP", "CPULOAD", "GPUTEMP", "GPULOAD"];

export function validMask(mask: Theme3dSensorMask): boolean {
  return [mask.x, mask.y].every((n) => Number.isInteger(n) && n >= 0 && n <= 100)
    && mask.slots.length >= 1 && mask.slots.length <= 4
    && mask.slots.every((s) => s.metric != null && metricLabelKey(s.metric) !== null
      && s.source?.type !== "command"
      && (s.bar_max == null || (s.bar_max >= 0 && s.bar_max <= 1_000_000)));
}

export function toggleMask(entry: LcdConfig, enabled: boolean) {
  const active = entry.theme3d;
  if (!active || !!active.sensor_mask === enabled) return;
  const prefs = preferences(entry);
  if (enabled) {
    active.sensor_mask = prefs.saved_mask && validMask(prefs.saved_mask)
      ? prefs.saved_mask : { x: 50, y: 100, slots: defaults.slice(0, 2).map(slot) };
    delete prefs.saved_mask;
  } else {
    prefs.saved_mask = active.sensor_mask;
    delete active.sensor_mask;
  }
}

export function addReading(mask: Theme3dSensorMask) {
  if (mask.slots.length >= 4) return;
  const metric = defaults.find((id) => !mask.slots.some((s) => s.metric === id));
  if (metric) mask.slots.push(slot(metric));
}

export function copyPreset<T>(value: T): T {
  return JSON.parse(JSON.stringify(value));
}

export function validLighting(targets: LightingTarget[]): boolean {
  return targets.length <= 32 && new Set(targets.map((target) => target.device_id)).size === targets.length
    && targets.every((target) => target.device_id.length > 0 && new TextEncoder().encode(target.device_id).length <= 512
      && target.brightness >= 0 && target.brightness <= 100 && Math.abs(target.delay_ms) <= 2000
      && target.rotation >= 0 && target.rotation < 45);
}

export function validPresetName(name: string, existing: string[]): boolean {
  return name.length > 0 && name.length <= 48 && !/[\p{Cc}\u202a-\u202e\u2066-\u2069]/u.test(name)
    && !existing.some((other) => other.toLowerCase() === name.toLowerCase());
}
