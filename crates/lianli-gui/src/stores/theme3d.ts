import { defineStore } from "pinia";
import { ref } from "vue";
import { useIpc } from "@/composables/useIpc";
import type { Theme3dLibrary, Theme3dSummary } from "@/types";

export const useTheme3dStore = defineStore("theme3d", () => {
  const ipc = useIpc();
  const themes = ref<Theme3dSummary[]>([]);
  const folder = ref<string | null>(null);
  const error = ref("");
  const loading = ref(false);

  async function load() {
    loading.value = true;
    try {
      // Daemons that predate the library folder answer with the bare theme list.
      const library = await ipc.request<Theme3dLibrary | Theme3dSummary[]>("List3dThemes");
      themes.value = Array.isArray(library) ? library : library.themes;
      folder.value = Array.isArray(library) ? null : library.folder;
      error.value = "";
    } catch (reason) {
      themes.value = [];
      folder.value = null;
      error.value = String(reason);
    } finally {
      loading.value = false;
    }
  }

  return { themes, folder, error, loading, load };
});
