<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useDaemonStore } from "@/stores/daemon";
import type { LcdConfig, SensorCategory, Theme3dPreset, Theme3dSensorMask, Theme3dSlotConfig, Theme3dSummary } from "@/types";
import { useTranslate } from "@/i18n";
import { useConfigStore } from "@/stores/config";
import { useLcdStore } from "@/stores/lcd";
import { useTheme3dStore } from "@/stores/theme3d";
import { enumerateSensorsAsOptions, decodeOption, sourceKey, sourceToConfig } from "@/stores/sensorOptions";
import { AUTOMATIC_CATEGORIES, THEME3D_METRICS, barMaxSuffix, metricCategory, metricLabelKey } from "@/utils/theme3dMetrics";
import { addReading, preferences, selectVideo, toggleMask, validMask } from "@/utils/theme3dPresets";
import NumberField from "@/components/common/NumberField.vue";
import SensorSelect from "@/components/common/SensorSelect.vue";
import Theme3dGrid from "@/components/lcd/Theme3dGrid.vue";
import ThemeLighting from "@/components/lcd/ThemeLighting.vue";
import ThemePresets from "./ThemePresets.vue";
import ThemeMaskPreview from "./ThemeMaskPreview.vue";

const props = defineProps<{ entry: LcdConfig }>();

const t = useTranslate();
const config = useConfigStore();
const lcd = useLcdStore();
const store = useTheme3dStore();
const daemon = useDaemonStore();

const selectedTheme = computed(() => props.entry.theme3d?.theme || null);
const summary = computed(() => store.themes.find((theme) => theme.id === selectedTheme.value) ?? null);
const supportsPresets = computed(() => !!daemon.info?.capabilities?.includes("theme3d_presets"));
const mask = computed(() => supportsPresets.value ? props.entry.theme3d?.sensor_mask : undefined);
const slots = computed(() => mask.value?.slots ?? props.entry.theme3d?.slots);
const layout = computed(() => mask.value?.slots ?? summary.value?.slots ?? []);

// Categories the daemon finds a sensor for on this machine; null until it answers.
const foundCategories = ref<Set<SensorCategory> | null>(null);
watch([() => daemon.connected, () => daemon.info?.instance_id, () => daemon.socketPath], async (_, __, onCleanup) => {
  foundCategories.value = null;
  if (!daemon.connected) return;
  let current = true;
  onCleanup(() => { current = false; });
  try {
    const sources = await lcd.suggestSensorSources(AUTOMATIC_CATEGORIES);
    if (!current) return;
    foundCategories.value = new Set(AUTOMATIC_CATEGORIES.filter((_, index) => sources[index]));
  } catch {
    // Without an answer the metric table decides.
  }
}, { immediate: true });

function hasAutomaticSensor(metric: string): boolean {
  const category = metricCategory(metric);
  return category !== null && (foundCategories.value?.has(category) ?? true);
}

const MISSING_SENSOR = "missing";

const sensorOptions = computed(() => [
  { label: t("lcd.theme3d.automatic"), value: "" },
  ...enumerateSensorsAsOptions(config.sensors, false),
]);

function selectTheme(theme: Theme3dSummary) {
  if (selectVideo(props.entry, theme, supportsPresets.value)) config.markDirty();
}

function setMask(enabled: boolean) {
  toggleMask(props.entry, enabled);
  config.markDirty();
}

function applyMask(value: Theme3dSensorMask) {
  if (!props.entry.theme3d) return;
  props.entry.theme3d.sensor_mask = value;
  config.markDirty();
}

function saveMasks(items: Theme3dPreset<Theme3dSensorMask>[]) {
  preferences(props.entry).mask_presets = items;
  config.markDirty();
}

function positionMask(x: number, y: number) {
  if (mask.value) applyMask({ ...mask.value, x, y });
}

function changeReadings(index?: number) {
  if (!mask.value) return;
  if (index === undefined) addReading(mask.value);
  else if (mask.value.slots.length > 1) mask.value.slots.splice(index, 1);
  config.markDirty();
}

function slotConfig(index: number): Theme3dSlotConfig {
  if (mask.value) return mask.value.slots[index];
  const settings = (props.entry.theme3d ??= { theme: "", slots: [] });
  while (settings.slots.length <= index) settings.slots.push({ metric: null, source: null, bar_max: null });
  return settings.slots[index];
}

function metricOf(index: number): string {
  return slots.value?.[index]?.metric ?? summary.value?.slots[index]?.metric ?? "";
}

function barSuffix(index: number): string | null {
  return barMaxSuffix(metricOf(index));
}

function showsBarMax(index: number): boolean {
  return (!!mask.value || !!summary.value?.slots[index]?.has_bar) && barSuffix(index) !== null;
}

const metricOptions = computed(() =>
  (mask.value ? Object.keys(THEME3D_METRICS) : summary.value?.labels ?? []).map((metric) => {
    const key = metricLabelKey(metric);
    return { label: key ? t(key) : metric, value: metric };
  }),
);

function onMetric(index: number, value: string) {
  if (value === metricOf(index)) return;
  const slot = slotConfig(index);
  slot.metric = value;
  slot.source = null;
  slot.bar_max = null;
  config.markDirty();
}

const sensorValues = computed(() =>
  layout.value.map((_, index) => {
    const source = slots.value?.[index]?.source;
    if (!source) return "";
    const key = sourceKey(source);
    const sensor = config.sensors.find((s) => sourceKey(sourceToConfig(s.source)) === key);
    return sensor ? JSON.stringify(sensor.source) : MISSING_SENSOR;
  }),
);

function sensorMissing(index: number): boolean {
  return sensorValues.value[index] === MISSING_SENSOR;
}

function sensorOptionsFor(index: number) {
  if (!sensorMissing(index)) return sensorOptions.value;
  return [{ label: t("lcd.theme3d.sensorMissing"), value: MISSING_SENSOR }, ...sensorOptions.value];
}

function needsSensorPick(index: number): boolean {
  return !slots.value?.[index]?.source && !hasAutomaticSensor(metricOf(index));
}

function missingSensorHint(index: number): string {
  return t(
    hasAutomaticSensor(metricOf(index)) ? "lcd.theme3d.sensorMissingHint" : "lcd.theme3d.sensorMissingNoAutomaticHint",
  );
}

function onSensor(index: number, value: string) {
  if (value === MISSING_SENSOR || value === sensorValues.value[index]) return;
  slotConfig(index).source = decodeOption(value);
  config.markDirty();
}

function onBarMax(index: number, value: number | null) {
  slotConfig(index).bar_max = value;
  config.markDirty();
}
</script>

<template>
  <div class="theme3d-panel">
    <Theme3dGrid :selected="selectedTheme" @select="selectTheme" />
    <ThemeLighting
      v-if="entry.theme3d && (summary?.has_lighting || entry.theme3d.lighting?.length)"
      :settings="entry.theme3d"
      :available="!!summary?.has_lighting"
      :preset-entry="supportsPresets ? entry : undefined"
    />
    <n-alert v-if="selectedTheme && !summary && store.loaded && !store.loading && !store.error" type="warning">
      {{ t("lcd.theme3d.missingTheme", { theme: selectedTheme }) }}
    </n-alert>
    <section v-if="supportsPresets && summary && entry.theme3d" class="mask">
      <div class="heading">
        <h4>{{ t("lcd.theme3d.mask.title") }}</h4>
        <n-switch size="small" :value="!!mask" :aria-label="t('lcd.theme3d.mask.title')" @update:value="setMask" />
      </div>
      <p class="muted hint">{{ t("lcd.theme3d.mask.hint") }}</p>
      <template v-if="mask">
        <ThemePresets :label="t('lcd.theme3d.presets.mask')" :items="entry.theme3d_preferences?.mask_presets ?? []"
          :current="mask" :can-apply="validMask" :unavailable="t('lcd.theme3d.mask.invalid')"
          @apply="applyMask" @change="saveMasks" />
        <ThemeMaskPreview :mask="mask" :preview-jpeg="summary.preview_jpeg_base64" @position="positionMask" />
        <n-button v-if="mask.slots.length < 4" size="small" secondary @click="changeReadings()">
          {{ t("lcd.theme3d.mask.add") }}
        </n-button>
      </template>
    </section>
    <div v-if="summary && layout.length" class="slots">
      <div v-for="(_, index) in layout" :key="index" class="slot">
        <div class="heading">
          <h4 class="slot-title">{{ t("lcd.theme3d.slot", { n: index + 1 }) }}</h4>
          <n-button v-if="mask && layout.length > 1" size="tiny" quaternary @click="changeReadings(index)">
            {{ t("common.remove") }}
          </n-button>
        </div>
        <div class="field">
          <label class="muted">{{ t("lcd.theme3d.shows") }}</label>
          <n-select
            size="small"
            :value="metricOf(index)"
            :options="metricOptions"
            @update:value="(v: string) => onMetric(index, v)"
          />
        </div>
        <div class="field">
          <label class="muted">{{ t("lcd.theme3d.sensor") }}</label>
          <SensorSelect
            size="small"
            filterable
            :value="sensorValues[index]"
            :options="sensorOptionsFor(index)"
            @update:value="(v: string) => onSensor(index, v)"
          />
          <p v-if="sensorMissing(index)" class="muted hint">{{ missingSensorHint(index) }}</p>
          <p v-if="needsSensorPick(index)" class="muted hint">{{ t("lcd.theme3d.noAutomaticSensor") }}</p>
        </div>
        <div v-if="showsBarMax(index)" class="field">
          <label class="muted">{{ t("lcd.theme3d.barMax") }}</label>
          <NumberField
            :model-value="slots?.[index]?.bar_max ?? null"
            :label="t('lcd.theme3d.barMax')"
            :unit="barSuffix(index) ?? undefined"
            :min="0"
            :max="1000000"
            :precision="2"
            @update:model-value="(v) => onBarMax(index, v)"
          />
          <n-button
            v-if="slots?.[index]?.bar_max != null"
            size="tiny"
            quaternary
            @click="onBarMax(index, null)"
          >
            {{ t("lcd.theme3d.barMaxReset") }}
          </n-button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.theme3d-panel {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.mask {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.heading { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
.heading h4 { margin: 0; }
.slots {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  gap: 16px;
}
.slot {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.slot-title {
  margin: 0;
  font-size: 13px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.hint {
  margin: 0;
  font-size: 12px;
}
</style>
