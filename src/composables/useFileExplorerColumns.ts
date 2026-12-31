import { computed, onMounted, onUnmounted, ref } from 'vue';
import type { View } from '../utils/explorer';

export function useFileExplorerColumns(view: () => View, showTags = () => true) {
  const visibleCols = computed(() => new Set(view().columns.filter(k=>k!=='tags'||showTags())));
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
    const cell = handle.parentElement as HTMLTableCellElement;
    const startWidth = cell.getBoundingClientRect().width;
    // Freeze the rendered widths before changing a percentage or automatic column.
    const measured: Record<string, number> = {};
    for (const header of Array.from((cell.parentElement as HTMLTableRowElement).cells)) {
      const key = header.dataset.column;
      const pixels = header.getBoundingClientRect().width;
      if (key && pixels) measured[key] = pixels;
    }
    const minimum = column === 'thumb' ? 32 : column === 'name' ? 80 : 50;
    handle.setPointerCapture(event.pointerId);
    handle.onpointermove = e => {
      if (e.pointerId !== event.pointerId) return;
      const pixels = Math.max(minimum, startWidth + e.clientX - start);
      view().widths = { ...view().widths, ...measured, [column]: pixels };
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
