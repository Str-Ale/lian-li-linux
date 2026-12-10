import { defineStore } from "pinia";
import { ref } from "vue";
import { useIpc } from "@/composables/useIpc";
import type { Theme3dSummary } from "@/types";

export const useTheme3dStore = defineStore("theme3d", () => {
  const ipc = useIpc();
  const themes = ref<Theme3dSummary[]>([]);
  const loading = ref(false);

  async function load() {
    loading.value = true;
    try {
      themes.value = await ipc.request<Theme3dSummary[]>("List3dThemes");
    } catch {
      themes.value = [];
    } finally {
      loading.value = false;
    }
  }

  return { themes, loading, load };
});
