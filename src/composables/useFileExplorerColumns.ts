import { computed, onMounted, onUnmounted, ref } from 'vue';
import type { View } from '../utils/explorer';

export function useFileExplorerColumns(view: () => View) {
  const visibleCols = computed(() => new Set(view().columns));
  const colPickerOpen = ref(false);
  const colPickerRef = ref<HTMLElement | null>(null);

  const toggleCol = (col: string) => {
    const next = new Set(visibleCols.value);
    if (!next.delete(col)) next.add(col);
    view().columns = [...next];
  };
  const colCount = computed(() => 2 + visibleCols.value.size);
  const resize = (event: PointerEvent, column: string) => {
    const handle = event.currentTarget as HTMLElement;
    const start = event.clientX;
    const width = handle.parentElement!.offsetWidth;
    handle.setPointerCapture(event.pointerId);
    handle.onpointermove = e => {
      view().widths[column] = Math.min(900,Math.max(50,width + e.clientX - start));
    };
    handle.onlostpointercapture = () => { handle.onpointermove = null };
  };
  const width = (col: string) => view().widths[col] ? { width: view().widths[col] + 'px' } : {};

  const onDocClick = (e: MouseEvent) => {
    if (colPickerOpen.value && colPickerRef.value && !colPickerRef.value.contains(e.target as Node)) {
      colPickerOpen.value = false;
    }
  };

  onMounted(() => document.addEventListener('click', onDocClick));
  onUnmounted(() => document.removeEventListener('click', onDocClick));

  return {
    visibleCols, resize, width,
    colPickerOpen,
    colPickerRef,
    toggleCol,
    colCount,
  };
}
