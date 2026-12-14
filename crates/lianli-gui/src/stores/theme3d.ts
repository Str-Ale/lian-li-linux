import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { useDaemonStore } from "@/stores/daemon";
import { useIpc } from "@/composables/useIpc";
import type { Theme3dLibrary, Theme3dSummary } from "@/types";

export const useTheme3dStore = defineStore("theme3d", () => {
  const ipc = useIpc();
  const daemon = useDaemonStore();
  const themes = ref<Theme3dSummary[]>([]);
  const folder = ref<string | null>(null);
  const error = ref("");
  const loading = ref(false);
  const loaded = ref(false);
  let generation = 0;

  watch([() => daemon.connected, () => daemon.info?.instance_id, () => daemon.socketPath], () => {
    generation++;
    themes.value = [];
    folder.value = null;
    error.value = "";
    loading.value = false;
    loaded.value = false;
    if (daemon.connected) void load();
  });

  async function load() {
    if (loading.value) return;
    const current = generation;
    loading.value = true;
    try {
      // Daemons that predate the library folder answer with the bare theme list.
      const library = await ipc.request<Theme3dLibrary | Theme3dSummary[]>("List3dThemes", null, daemon.info?.instance_id);
      if (current !== generation) return;
      loaded.value = true;
      themes.value = Array.isArray(library) ? library : library.themes;
      folder.value = Array.isArray(library) ? null : library.folder;
      error.value = "";
    } catch (reason) {
      if (current !== generation) return;
      loaded.value = false;
      themes.value = [];
      folder.value = null;
      error.value = String(reason);
    } finally {
      if (current === generation) loading.value = false;
    }
  }

  return { themes, folder, error, loading, loaded, load };
});
