<script setup lang="ts">
import { onMounted } from "vue";
import { RefreshCw } from "lucide-vue-next";
import { useTranslate } from "@/i18n";
import { useTheme3dStore } from "@/stores/theme3d";
import type { Theme3dSummary } from "@/types";

defineProps<{ selected: string | null }>();
const emit = defineEmits<{ select: [summary: Theme3dSummary] }>();

const t = useTranslate();
const store = useTheme3dStore();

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
    <p v-if="!store.loading && store.themes.length === 0" class="muted">{{ t("lcd.theme3d.empty") }}</p>
    <div v-else class="theme-grid">
      <button
        v-for="theme in store.themes"
        :key="theme.theme_json"
        type="button"
        class="theme-tile"
        :class="{ active: theme.theme_json === selected }"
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
