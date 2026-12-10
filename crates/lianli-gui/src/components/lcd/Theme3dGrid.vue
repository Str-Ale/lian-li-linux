<script setup lang="ts">
import { computed, onMounted } from "vue";
import { RefreshCw } from "lucide-vue-next";
import { useTranslate } from "@/i18n";
import { useTheme3dStore } from "@/stores/theme3d";
import type { Theme3dSummary } from "@/types";

defineProps<{ selected: string | null }>();
const emit = defineEmits<{ select: [summary: Theme3dSummary] }>();

const t = useTranslate();
const store = useTheme3dStore();

const GUIDE = "docs/hs2-oled-curve.md";

function shellQuote(value: string): string {
  return /^[\w@%+=:,./-]+$/.test(value) ? value : `'${value.replace(/'/g, "'\\''")}'`;
}

const importCommand = computed(() => {
  const source = `<${t("lcd.theme3d.sourceFolder")}>`;
  const destination = store.folder ? ` --dest ${shellQuote(store.folder)}` : "";
  return `hs2-3d-import --source ${source}${destination}`;
});

onMounted(() => {
  void store.load();
});
</script>

<template>
  <div class="theme-grid-wrap">
    <div class="theme-grid-head">
      <n-button size="small" quaternary :loading="store.loading" @click="store.load()">
        <template #icon><RefreshCw :size="14" /></template>
        {{ t("lcd.theme3d.refresh") }}
      </n-button>
    </div>
    <n-alert v-if="store.error" type="error">{{ t("lcd.theme3d.loadFailed", { error: store.error }) }}</n-alert>
    <div v-else-if="!store.loading && store.themes.length === 0" class="theme-empty">
      <p>{{ store.folder ? t("lcd.theme3d.emptyIn", { folder: store.folder }) : t("lcd.theme3d.empty") }}</p>
      <p>{{ t("lcd.theme3d.importHint") }}</p>
      <code class="theme-command">{{ importCommand }}</code>
      <p class="muted">{{ t("lcd.theme3d.guide", { guide: GUIDE }) }}</p>
    </div>
    <div v-else class="theme-grid">
      <button
        v-for="theme in store.themes"
        :key="theme.theme_json"
        type="button"
        class="theme-tile"
        :class="{ active: theme.id === selected }"
        @click="emit('select', theme)"
      >
        <img :src="`data:image/jpeg;base64,${theme.preview_jpeg_base64}`" :alt="theme.name" />
        <span class="theme-name">{{ theme.name }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.theme-grid-head {
  display: flex;
  justify-content: flex-end;
  margin-bottom: 8px;
}
.theme-empty {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.theme-empty p {
  margin: 0;
}
.theme-command {
  display: block;
  padding: 8px 10px;
  border-radius: 6px;
  background: var(--md-surface-container-highest);
  font-family: var(--font-mono);
  font-size: 12px;
  overflow-wrap: anywhere;
  user-select: all;
}
.theme-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
  gap: 10px;
}
.theme-tile {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  padding: 6px;
  border: 2px solid transparent;
  border-radius: 8px;
  background: transparent;
  color: inherit;
  cursor: pointer;
}
.theme-tile.active {
  border-color: var(--n-color-target, currentColor);
}
.theme-tile img {
  width: 100%;
  aspect-ratio: 2288 / 1080;
  object-fit: cover;
  border-radius: 4px;
  background: #000;
}
.theme-name {
  font-size: 12px;
  text-align: center;
}
</style>
