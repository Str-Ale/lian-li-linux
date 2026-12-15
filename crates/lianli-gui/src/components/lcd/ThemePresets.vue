<script setup lang="ts" generic="T">
import { computed, ref } from "vue";
import { Trash2 } from "lucide-vue-next";
import type { Theme3dPreset } from "@/types";
import { useTranslate } from "@/i18n";
import { copyPreset, validPresetName } from "@/utils/theme3dPresets";

const props = defineProps<{
  label: string;
  items: Theme3dPreset<T>[];
  current: T;
  canApply: (value: T) => boolean;
  unavailable: string;
}>();
const emit = defineEmits<{ apply: [value: T]; change: [items: Theme3dPreset<T>[]] }>();
const t = useTranslate();
const name = ref("");
const selected = ref<string | null>(null);
const chosen = computed(() => props.items.find((item) => item.name === selected.value));
const options = computed(() => props.items.map((item) => ({ value: item.name, label: item.name })));
const valid = computed(() => validPresetName(name.value.trim(), props.items.map((item) => item.name)));
const limit = 32;

function create() {
  if (!valid.value || props.items.length >= limit) return;
  selected.value = name.value.trim();
  emit("change", [...props.items, { name: selected.value, value: copyPreset(props.current) }]);
  name.value = "";
}

function update() {
  if (!chosen.value) return;
  emit("change", props.items.map((item) => item === chosen.value
    ? { name: item.name, value: copyPreset(props.current) } : item));
}

function remove() {
  if (!chosen.value) return;
  emit("change", props.items.filter((item) => item !== chosen.value));
  selected.value = null;
}

function apply() {
  if (chosen.value && props.canApply(chosen.value.value)) emit("apply", copyPreset(chosen.value.value));
}
</script>

<template>
  <div class="presets">
    <div v-if="items.length" class="row">
      <n-select size="small" class="field" v-model:value="selected" :options="options"
        :placeholder="label" :aria-label="label" clearable />
      <n-button size="small" :disabled="!chosen || !canApply(chosen.value)" @click="apply">
        {{ t("common.apply") }}
      </n-button>
      <template v-if="chosen">
        <n-popconfirm :positive-text="t('common.confirm')" :negative-text="t('common.cancel')" @positive-click="update">
          <template #trigger>
            <n-button size="small" secondary>{{ t("lcd.theme3d.presets.update") }}</n-button>
          </template>
          {{ t("lcd.theme3d.presets.replace", { name: chosen.name }) }}
        </n-popconfirm>
        <n-popconfirm :positive-text="t('common.delete')" :negative-text="t('common.cancel')" @positive-click="remove">
          <template #trigger>
            <n-button size="small" quaternary :aria-label="t('common.delete')" :title="t('common.delete')">
              <template #icon><Trash2 :size="15" /></template>
            </n-button>
          </template>
          {{ t("lcd.theme3d.presets.remove", { name: chosen.name }) }}
        </n-popconfirm>
      </template>
    </div>
    <p v-if="chosen && !canApply(chosen.value)" class="muted">{{ unavailable }}</p>
    <form v-if="items.length < limit" class="row" @submit.prevent="create">
      <n-input size="small" class="field" v-model:value="name" :maxlength="48"
        :placeholder="t('lcd.theme3d.presets.name')" :input-props="{ 'aria-label': label }" />
      <n-button size="small" attr-type="submit" secondary :disabled="!valid">{{ t("lcd.theme3d.presets.create") }}</n-button>
    </form>
    <p v-else class="muted">{{ t("lcd.theme3d.presets.limit", { count: limit }) }}</p>
    <p v-if="name.trim() && !valid" class="muted">{{ t("lcd.theme3d.presets.invalid") }}</p>
  </div>
</template>

<style scoped>
.presets { display: grid; gap: 6px; margin: 4px 0; }
.row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
.field { flex: 1 1 160px; min-width: 0; }
p { margin: 0; font-size: 12px; }
</style>
