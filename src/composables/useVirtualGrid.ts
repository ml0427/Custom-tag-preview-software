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
  gap?: number;
  overscanRows?: number;
  coverSize?: () => number;
  infoHeight?: () => number;
  paddingInline?: number;
}

/** Height reserved below the 3:4 cover for the compact card metadata. */
export const DEFAULT_GRID_INFO_HEIGHT = 74;

export const gridInfoHeight = (mode: Density) =>
  mode === 'cover' ? 0 : mode === 'organize' ? 120 : DEFAULT_GRID_INFO_HEIGHT;

export function getEvenColumnCount(width: number, target = 150, gap = 14): number {
  if (!Number.isFinite(width) || width < 1 || !Number.isFinite(target) || target < 1) return 2;
  return Math.min(24, Math.max(2, 2 * Math.floor((width + gap) / (2 * (target + gap)))));
}

export const getEstimatedRowHeight = (
  containerWidth: number, columnCount: number, gap = 14, infoHeight = DEFAULT_GRID_INFO_HEIGHT,
): number => {
  if (containerWidth <= 0) return 220;
  const cardWidth = Math.max(1, (containerWidth - gap * (columnCount - 1)) / columnCount);
  return Math.ceil(cardWidth * 4 / 3 + infoHeight + gap);
};

export const getVirtualGridRange = (
  itemCount: number,
  columnCount: number,
  rowHeight: number,
  scrollTop: number,
  viewportHeight: number,
  overscanRows = 2,
): VirtualGridRange => {
  const safeCount = Math.max(0, Math.floor(itemCount));
  const safeColumns = Math.max(2, Math.floor(columnCount));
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
  const gap = options.gap ?? 14;
  const overscanRows = options.overscanRows ?? 2;
  const containerWidth = ref(0);
  const viewportHeight = ref(0);
  const scrollTop = ref(0);
  const columnCount = computed(() => getEvenColumnCount(containerWidth.value, options.coverSize?.(), gap));
  // Cards have a fixed aspect ratio and fixed metadata area. Observing the row
  // itself would feed its old CSS height back into the new density calculation.
  const rowHeight = computed(() => getEstimatedRowHeight(
    containerWidth.value, columnCount.value, gap, options.infoHeight?.(),
  ));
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
