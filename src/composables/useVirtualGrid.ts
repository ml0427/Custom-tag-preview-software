import type { View } from '../utils/explorer';
import type { Density } from './useGalleryViewState';
import { computed, onMounted, onUnmounted, ref, type Ref } from 'vue';

export interface VirtualGridRange {
  startRow: number;
  endRow: number;
  startIndex: number;
  endIndex: number;
  topSpacerHeight: number;
  bottomSpacerHeight: number;
  totalRows: number;
}

export interface VirtualGridOptions {
  overscanRows?: number;
  coverSize?: () => number;
  density?: () => Density;
  showTags?: () => boolean;
  layout?: () => View['layout'];
  paddingInline?: number;
}

// Each cell includes its own padding so all spacers use the exact rendered pitch.
export function getGridMetrics(
  width: number,
  layout: View['layout'],
  coverSize: number,
  density: Density = 'standard',
  showTags = false,
) {
  const available = Number.isFinite(width) && width > 0 ? Math.floor(width) : 1;
  const rows = (icon: number, pitch: number, target?: number) => {
    const columns = target ? Math.max(1, Math.floor(available / target)) : 1;
    return { columns, icon, pitch, track: 'minmax(0, 1fr)' };
  };
  switch (layout) {
    case 'small': return rows(18, 28, 200);
    case 'list': return rows(16, 24);
    case 'tiles': return rows(48, 72, 260);
    case 'content': return rows(48, 76);
  }
  const fallback = layout === 'extraLarge' ? 200 : layout === 'medium' ? 72 : 120;
  const icon = Number.isFinite(coverSize) && coverSize > 0 ? Math.round(coverSize) : fallback;
  const target = Math.max(98, icon + 20);
  const columns = Math.max(1, Math.floor(available / target));
  // Organize already reserves a tag row. Standard uses 22px plus a 4px gap.
  const info = density === 'cover' ? 0 : density === 'organize' ? 106 : 42 + (showTags ? 26 : 0);
  return { columns, icon, pitch: icon + info + 12, track: 'min(100%, ' + target + 'px)' };
}

export const getVirtualGridRange = (
  itemCount: number,
  columnCount: number,
  rowHeight: number,
  scrollTop: number,
  viewportHeight: number,
  overscanRows = 2,
): VirtualGridRange => {
  const safeCount = Math.max(0, Math.floor(itemCount));
  const safeColumns = Math.max(1, Math.floor(columnCount));
  const safeRowHeight = Math.max(1, rowHeight);
  const totalRows = Math.ceil(safeCount / safeColumns);
  const safeScrollTop = Number.isFinite(scrollTop) && scrollTop > 0 ? scrollTop : 0;
  const safeViewportHeight = Number.isFinite(viewportHeight) && viewportHeight > 0 ? viewportHeight : 0;
  const safeOverscan = Math.max(0, Math.floor(overscanRows));
  const visibleRowCount = Math.max(1, Math.ceil(safeViewportHeight / safeRowHeight));
  const maxStartRow = Math.max(0, totalRows - visibleRowCount);
  const startRow = Math.min(
    maxStartRow,
    Math.max(0, Math.floor(safeScrollTop / safeRowHeight) - safeOverscan),
  );
  const endRow = Math.min(
    totalRows,
    Math.max(
      startRow + (safeCount > 0 ? 1 : 0),
      Math.ceil((safeScrollTop + safeViewportHeight) / safeRowHeight) + safeOverscan,
    ),
  );
  const startIndex = Math.min(safeCount, startRow * safeColumns);
  const endIndex = Math.min(safeCount, endRow * safeColumns);

  return {
    startRow,
    endRow,
    startIndex,
    endIndex,
    topSpacerHeight: startRow * safeRowHeight,
    bottomSpacerHeight: Math.max(0, (totalRows - endRow) * safeRowHeight),
    totalRows,
  };
};

export function useVirtualGrid<T>(
  items: Ref<T[]>,
  containerRef: Ref<HTMLElement | null>,
  options: VirtualGridOptions = {},
) {
  const overscanRows = options.overscanRows ?? 2;
  const containerWidth = ref(0);
  const viewportHeight = ref(0);
  const scrollTop = ref(0);
  const metrics = computed(() => getGridMetrics(
    containerWidth.value, options.layout?.(), options.coverSize?.() ?? 0, options.density?.(), options.showTags?.(),
  ));
  const columnCount = computed(() => metrics.value.columns);
  const rowHeight = computed(() => metrics.value.pitch);
  const range = computed(() => getVirtualGridRange(
    items.value.length,
    columnCount.value,
    rowHeight.value,
    scrollTop.value,
    viewportHeight.value,
    overscanRows,
  ));
  const visibleItems = computed(() => items.value.slice(range.value.startIndex, range.value.endIndex));

  let containerResizeObserver: ResizeObserver | null = null;

  const updateContainerMetrics = (element: HTMLElement | null = containerRef.value) => {
    if (!element) return;
    if (!element.clientWidth) return;
    containerWidth.value = element.clientWidth - (options.paddingInline ?? 0);
    viewportHeight.value = element.clientHeight;
  };

  const setScrollTop = (nextScrollTop: number) => {
    scrollTop.value = Number.isFinite(nextScrollTop) && nextScrollTop > 0 ? nextScrollTop : 0;
  };

  onMounted(() => {
    const element = containerRef.value;
    if (!element) return;
    updateContainerMetrics(element);
    if (typeof ResizeObserver !== 'undefined') {
      containerResizeObserver = new ResizeObserver(() => updateContainerMetrics(element));
      containerResizeObserver.observe(element);
    }
  });

  onUnmounted(() => {
    containerResizeObserver?.disconnect();
  });

  return {
    metrics,
    columnCount,
    rowHeight,
    viewportHeight,
    scrollTop,
    range,
    visibleItems,
    topSpacerHeight: computed(() => range.value.topSpacerHeight),
    bottomSpacerHeight: computed(() => range.value.bottomSpacerHeight),
    setScrollTop,
    updateContainerMetrics,
  };
}
