<script setup lang="ts">
import { computed } from "vue";
import type { LcdConfig, LightingTarget, RgbDeviceCapabilities, Theme3dPreset, Theme3dSettings } from "@/types";
import { preferences, validLighting } from "@/utils/theme3dPresets";
import ThemePresets from "./ThemePresets.vue";
import { useTranslate } from "@/i18n";
import { useConfigStore } from "@/stores/config";
import { useDevicesStore } from "@/stores/devices";
import { useDeviceNamesStore } from "@/stores/deviceNames";
import { rgbDeviceLabels } from "@/utils/deviceNames";
import { motherboardSyncEnabled, portsMerged, quickSyncControls } from "@/components/rgb/syncSettings";
import NumberField from "@/components/common/NumberField.vue";

const props = defineProps<{ settings: Theme3dSettings; available: boolean; presetEntry?: LcdConfig }>();
const config = useConfigStore();
const devices = useDevicesStore();
const names = useDeviceNamesStore();
const t = useTranslate();
const caps = computed(() => config.rgbCaps.filter((cap) => cap.theme_lighting && !cap.rf_owned));
const labels = computed(() => rgbDeviceLabels(caps.value, devices.labels));
const positions = computed(() => [
  { value: "across", label: t("lcd.theme3d.across") },
  { value: "reverse", label: t("lcd.theme3d.reverse") },
  { value: "left", label: t("lcd.theme3d.left") },
  { value: "right", label: t("lcd.theme3d.right") },
]);

function blocked(cap: RgbDeviceCapabilities): string {
  const rgb = config.rgb;
  const saved = rgb?.devices.find((d) => d.device_id === cap.device_id);
  if (!rgb?.enabled || !saved || !cap.zones.length ||
      (!saved.active_preset && !saved.regions?.length && !saved.zones.length)) {
    return t("lcd.theme3d.setupRgb");
  }
  if (rgb.openrgb_server || motherboardSyncEnabled(cap, rgb) || portsMerged(cap, rgb) || quickSyncControls(cap, rgb)) {
    return t("lcd.theme3d.owned");
  }
  return "";
}

const rows = computed(() => {
  const ids = new Set(caps.value.map((cap) => cap.device_id));
  for (const target of props.settings.lighting ?? []) ids.add(target.device_id);
  return [...ids].map((id, index) => {
    const cap = caps.value.find((c) => c.device_id === id);
    const target = props.settings.lighting?.find((item) => item.device_id === id);
    return {
      id, target, kind: cap?.theme_lighting,
      name: names.label(id, cap ? labels.value.get(id) ?? cap.device_name : t("lcd.theme3d.offline", { n: index + 1 })),
      reason: cap ? blocked(cap) : t("lcd.theme3d.unavailable"),
    };
  });
});

function canApply(targets: LightingTarget[]) {
  return props.available && validLighting(targets)
    && targets.every((target) => rows.value.some((row) => row.id === target.device_id && !row.reason));
}

function setTargets(targets: LightingTarget[]) {
  props.settings.lighting = targets;
  config.markDirty();
}

function savePresets(items: Theme3dPreset<LightingTarget[]>[]) {
  if (!props.presetEntry) return;
  preferences(props.presetEntry).lighting_presets = items;
  config.markDirty();
}

function toggle(id: string, enabled: boolean) {
  const targets = (props.settings.lighting ?? []).filter((target) => target.device_id !== id);
  if (enabled) {
    targets.push({ device_id: id, position: "across", brightness: 65, delay_ms: 0, rotation: 0 });
  }
  setTargets(targets);
}

function update(target: LightingTarget | undefined, change: Partial<LightingTarget>) {
  if (!target) return;
  Object.assign(target, change);
  config.markDirty();
}
</script>

<template>
  <section class="lighting">
    <h4>{{ t("lcd.theme3d.lighting") }}</h4>
    <p v-if="presetEntry" class="muted">{{ t("lcd.theme3d.presets.automatic") }}</p>
    <ThemePresets v-if="presetEntry && available" :key="settings.theme"
      :label="t('lcd.theme3d.presets.lighting')" :items="presetEntry.theme3d_preferences?.lighting_presets ?? []"
      :current="settings.lighting ?? []" :can-apply="canApply" :unavailable="t('lcd.theme3d.presets.blocked')"
      @apply="setTargets" @change="savePresets"
    />
    <p class="muted">{{ t("lcd.theme3d.timingHint") }}</p>
    <p v-if="!available || !rows.length" class="muted">{{ t("lcd.theme3d.unavailable") }}</p>
    <div v-for="row in rows" :key="row.id" class="device">
      <n-checkbox
        :checked="!!row.target"
        :disabled="!row.target && (!available || !!row.reason || (settings.lighting?.length ?? 0) >= 32)"
        @update:checked="(enabled) => toggle(row.id, enabled)"
      >
        {{ row.name }}
      </n-checkbox>
      <p v-if="row.reason" class="muted">{{ row.reason }}</p>
      <p v-else-if="row.kind === 'fan_scenes'" class="muted">{{ t("lcd.theme3d.scenes") }}</p>
      <div v-if="row.target && available && !row.reason" class="controls">
        <label>
          {{ t("lcd.theme3d.placement") }}
          <n-select size="small" :value="row.target.position" :options="positions"
            @update:value="(position) => update(row.target, { position })" />
        </label>
        <label>
          {{ t("lcd.theme3d.intensity") }}
          <NumberField :label="t('lcd.theme3d.intensity')" :model-value="row.target.brightness" unit="%"
            @update:model-value="(brightness) => update(row.target, { brightness })" />
        </label>
        <label>
          {{ t("lcd.theme3d.delay") }}
          <NumberField :label="t('lcd.theme3d.delay')" :model-value="row.target.delay_ms" unit="ms"
            :min="-2000" :max="2000" :step="10" @update:model-value="(delay_ms) => update(row.target, { delay_ms })" />
        </label>
        <label v-if="row.kind === 'ring'">
          {{ t("lcd.theme3d.rotation") }}
          <NumberField :label="t('lcd.theme3d.rotation')" :model-value="row.target.rotation" :max="44"
            @update:model-value="(rotation) => update(row.target, { rotation })" />
        </label>
      </div>
    </div>
  </section>
</template>

<style scoped>
.lighting, .device, label {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
h4, p { margin: 0; }
.device { margin-top: 6px; }
.controls {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(145px, 1fr));
  gap: 12px;
  padding-left: 22px;
}
label, .muted { font-size: 12px; }
</style>
