<script setup lang="ts">
import { computed } from "vue";
import NumberField from "@/components/common/NumberField.vue";
import { useTranslate } from "@/i18n";
import type { Theme3dSensorMask } from "@/types";
import { metricLabelKey } from "@/utils/theme3dMetrics";

const props = defineProps<{ mask: Theme3dSensorMask; previewJpeg: string }>();
const emit = defineEmits<{ position: [x: number, y: number] }>();
const t = useTranslate();

const samples: Record<string, [label: string, value: string, unit: string]> = {
  CPULOAD: ["CPU LOAD", "32", "%"],
  GPULOAD: ["GPU LOAD", "81", "%"],
  RAMLOAD: ["RAM LOAD", "47", "%"],
  DRVLOAD: ["DRIVE", "24", "%"],
  CPUTEMP: ["CPU TEMP", "56", "°C"],
  GPUTEMP: ["GPU TEMP", "63", "°C"],
  HDDTEMP: ["HDD TEMP", "38", "°C"],
  CPUFAN: ["CPU FAN", "1250", "RPM"],
  GPUFAN: ["GPU FAN", "1530", "RPM"],
  PUMPLIANLI: ["PUMP", "2480", "RPM"],
  CPUPWR: ["CPU PWR", "72", "W"],
  GPUPWR: ["GPU PWR", "185", "W"],
  CPUVOLTAGE: ["CPU VOLT", "1.18", "V"],
  GPUVOLTAGE: ["GPU VOLT", "0.96", "V"],
  CPUCLOCK_G: ["CPU CLK", "4.85", "GHz"],
  GPUCLOCK_G: ["GPU CLK", "2.40", "GHz"],
  RAM_GB: ["RAM", "15.2", "GB"],
  UPSPEED: ["UP", "5.2", "MB/s"],
  DOWNDSPEED: ["DOWN", "26.8", "MB/s"],
};

const cells = computed(() => props.mask.slots.map((slot) => {
  const metric = slot.metric ?? "";
  const key = metricLabelKey(metric);
  if (!key || !samples[metric]) return { label: "", value: "–", unit: "", title: "", fraction: 0 };
  const [label, value, unit] = samples[metric];
  const max = unit === "%" || unit === "°C" || !slot.bar_max || slot.bar_max < 0 ? 100 : slot.bar_max;
  return { label, value, unit, title: t(key), fraction: Math.min(1, Number(value) / max) };
}));
const width = computed(() => 352 * cells.value.length);
const left = computed(() => 48 + Math.round((2192 - width.value) * props.mask.x / 100));
const top = computed(() => 48 + Math.round(792 * props.mask.y / 100));
</script>

<template>
  <div class="mask-preview">
    <figure>
      <div class="panel">
        <img v-if="previewJpeg" :src="'data:image/jpeg;base64,' + previewJpeg" alt="" />
        <svg viewBox="0 0 2288 1080" text-anchor="middle" font-weight="600">
          <g :transform="`translate(${left} ${top})`">
            <rect :width="width" height="192" rx="20" fill="#06111f" fill-opacity=".86" />
            <g v-for="(cell, index) in cells" :key="index" :transform="`translate(${index * 352 + 176} 0)`">
              <title>{{ cell.title }}</title>
              <text y="56" fill="#c6e6ff" font-size="44">{{ cell.label }}</text>
              <text y="137" fill="white" font-size="78">{{ cell.value }}<tspan dx="10" font-size="42" fill="#64e7ff">{{ cell.unit }}</tspan></text>
              <rect x="-144" y="162" width="288" height="8" rx="4" fill="#34495c" />
              <rect x="-144" y="162" :width="288 * cell.fraction" height="8" rx="4" fill="#64e7ff" />
            </g>
          </g>
        </svg>
      </div>
      <figcaption class="muted">{{ t("lcd.theme3d.mask.sample") }}</figcaption>
    </figure>
    <div class="controls">
      <label>
        {{ t("lcd.theme3d.mask.horizontal") }}
        <NumberField :label="t('lcd.theme3d.mask.horizontal')" :model-value="mask.x" unit="%"
          @update:model-value="(x) => emit('position', x, mask.y)" />
      </label>
      <label>
        {{ t("lcd.theme3d.mask.vertical") }}
        <NumberField :label="t('lcd.theme3d.mask.vertical')" :model-value="mask.y" unit="%"
          @update:model-value="(y) => emit('position', mask.x, y)" />
      </label>
    </div>
  </div>
</template>

<style scoped>
.mask-preview {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 12px 16px;
  font-size: 12px;
}
figure { flex: 1 1 420px; min-width: 0; max-width: 580px; margin: 0; text-align: center; }
.panel {
  position: relative;
  aspect-ratio: 2288 / 1080;
  overflow: hidden;
  border-radius: var(--radius-sm);
  background: #000;
  margin-bottom: 6px;
}
.panel img, .panel svg { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
.controls {
  flex: 1 1 120px;
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
  max-width: 300px;
  gap: 10px;
}
label { display: grid; gap: 4px; }
</style>
