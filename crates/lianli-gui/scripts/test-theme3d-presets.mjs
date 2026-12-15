import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import ts from "typescript";

async function moduleUrl(name, metricsUrl = "") {
  const source = await readFile(new URL(`../src/utils/${name}.ts`, import.meta.url), "utf8");
  const js = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ES2021, module: ts.ModuleKind.ES2022 },
  }).outputText.replace("./theme3dMetrics", metricsUrl);
  return `data:text/javascript;base64,${Buffer.from(js).toString("base64")}`;
}
const {
  addReading, copyPreset, enterThemeMode, leaveThemeMode, preferences,
  selectVideo, toggleMask, validLighting, validMask, validPresetName,
} = await import(await moduleUrl("theme3dPresets", await moduleUrl("theme3dMetrics")));

const theme = (id, metrics) => ({
  id, video_mp4: id + "/video.mp4", slots: metrics.map((metric) => ({ metric, has_bar: true })),
  labels: metrics, has_lighting: !!metrics.length,
});
const day = theme("day", ["CPUTEMP", "CPUFAN"]);
const night = theme("night", ["GPUTEMP"]);
const cinema = theme("cinema", []);
const lights = [
  { device_id: "ring", position: "reverse", brightness: 100, delay_ms: -120, rotation: 2 },
  { device_id: "group1", position: "left", brightness: 65, delay_ms: 70, rotation: 0 },
  { device_id: "group3", position: "right", brightness: 65, delay_ms: 0, rotation: 0 },
];
const reading = { metric: "CPUFAN", source: { type: "aio_pump", device_id: "pump" }, bar_max: 3000 };
let entry = {
  type: "video", path: day.video_mp4, brightness: 87,
  theme3d: { theme: day.id, slots: [reading], lighting: copyPreset(lights) },
};
const select = (summary) => selectVideo(entry, summary, true);
const reload = () => { entry = JSON.parse(JSON.stringify(entry)); };

assert.equal(select(day), false);
toggleMask(entry, true);
const mask = entry.theme3d.sensor_mask;
assert.deepEqual(mask.slots.map((s) => s.metric), ["CPUTEMP", "CPULOAD"]);
mask.x = 17;
mask.y = 23;
mask.slots[1] = copyPreset(reading);
for (let i = 0; i < 5; i++) addReading(mask);
assert.equal(mask.slots.length, 4);
assert.ok(validMask(mask));
preferences(entry).mask_presets.push({ name: "Readings", value: copyPreset(mask) });
preferences(entry).lighting_presets.push({ name: "Blue hour", value: copyPreset(entry.theme3d.lighting) });
assert.ok(select(night));
assert.equal(entry.theme3d.lighting, undefined);
assert.equal(entry.theme3d.slots.length, 1);
assert.equal(entry.theme3d.slots[0].metric, null);
assert.deepEqual(entry.theme3d.sensor_mask, mask);
entry.theme3d.lighting = copyPreset(preferences(entry).lighting_presets[0].value);
entry.theme3d.lighting.splice(1, 1);
entry.theme3d.lighting[0].delay_ms = 200;
const nightLights = copyPreset(entry.theme3d.lighting);
entry.theme3d.sensor_mask.slots[1].source.device_id = "other";
assert.ok(select(cinema));
assert.equal(entry.theme3d.slots.length, 0);
assert.equal(entry.theme3d.lighting, undefined);
assert.equal(entry.theme3d.sensor_mask.slots[1].source.device_id, "other");
reload();
assert.deepEqual(preferences(entry).lighting_presets[0].value, lights);
assert.deepEqual(preferences(entry).mask_presets[0].value.slots[1], reading);
assert.ok(!JSON.stringify(preferences(entry)).includes(".mp4"));
assert.ok(select({ ...day, video_mp4: "moved/video.mp4" }));
assert.equal(entry.path, "moved/video.mp4");
assert.deepEqual(entry.theme3d.lighting, lights);
assert.deepEqual(entry.theme3d.slots[0], reading);
assert.equal(entry.theme3d.slots[1].metric, null);
assert.equal(entry.brightness, 87);
toggleMask(entry, false);
assert.equal(entry.theme3d.sensor_mask, undefined);
entry.theme3d.lighting = [];
select(night);
assert.deepEqual(entry.theme3d.lighting, nightLights);
reload();
select(day);
assert.equal(entry.theme3d.lighting?.length ?? 0, 0);
assert.equal(entry.theme3d.sensor_mask, undefined);
assert.deepEqual(entry.theme3d.slots[0], reading);
toggleMask(entry, true);
assert.deepEqual(entry.theme3d.sensor_mask, mask);

select(night);
leaveThemeMode(entry);
delete entry.theme3d;
reload();
enterThemeMode(entry);
select(night);
assert.deepEqual(entry.theme3d.sensor_mask, mask);
assert.deepEqual(entry.theme3d.lighting, nightLights);
select(theme("day", ["CPUTEMP"]));
assert.deepEqual(entry.theme3d.slots, [{ metric: null, source: null, bar_max: null }]);
for (let i = 0; i < 100; i++) {
  select(night);
  select(cinema);
}
assert.equal(preferences(entry).videos.length, 1);
const older = { path: day.video_mp4, theme3d: { theme: day.id, slots: [reading], lighting: lights } };
selectVideo(older, night, false);
assert.equal(older.theme3d_preferences, undefined);
assert.equal(older.theme3d.lighting, undefined);

assert.ok(validLighting(lights));
assert.ok(!validLighting([...lights, lights[0]]));
for (const bad of [{ rotation: 45 }, { brightness: 101 }, { delay_ms: -2001 }]) {
  assert.ok(!validLighting([{ ...lights[0], ...bad }]));
}
assert.ok(validPresetName("Quiet", ["Gaming"]));
assert.ok(!validPresetName("quiet", ["Quiet"]));
assert.ok(!validPresetName("bad\nname", []));
for (const bad of [{ x: 101 }, { y: -1 }, { slots: [] }, { slots: [...mask.slots, reading] },
  { slots: [{ metric: "unknown" }] }, { slots: [{ ...reading, source: { type: "command", cmd: "test" } }] }]) {
  assert.ok(!validMask({ ...mask, ...bad }));
}
console.log("3D per-video lighting, native readings, shared mask, preset isolation and compatibility passed");
