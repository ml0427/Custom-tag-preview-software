<script setup lang="ts">
import { ref, reactive, computed, watch, onBeforeUnmount, onMounted, onUnmounted, nextTick } from 'vue';
import { type Item, type FileItem } from '../api';
import { useItemTypes } from '../composables/useItemTypes';
import { useToast } from '../composables/useToast';
import { useContextMenu } from '../composables/useContextMenu';
import { useThumbnailLoader } from '../composables/useThumbnailLoader';
import { useFolderRuleActions } from '../composables/useFolderRuleActions';
import { isReadableFileItem } from '../utils/readableItem';
import { pathKey } from '../utils/pathKey';
import { revealRowTop, type Density } from '../composables/useGalleryViewState';
import { gridInfoHeight, useVirtualGrid } from '../composables/useVirtualGrid';
import ThumbnailCard from './ThumbnailCard.vue';

const props = defineProps<{
  items: FileItem[];
  coverSize: number;
  density: Density;
  itemByPath: Map<string, Item>;
  selectedItemPath: string | null;
  selectedPaths: string[];
  searchQuery?: string;
  scrollStateKey?: string;
  initialScrollTop?: number;
  showOpenCount?: boolean;
  isRandomOpening?: boolean;
}>();

const emit = defineEmits<{
  (e: 'click', item: FileItem, event: MouseEvent): void;
  (e: 'dblclick', item: FileItem): void;
  (e: 'randomOpen'): void;
  (e: 'read', item: FileItem): void;
  (e: 'showDetails', item: FileItem): void;
  (e: 'detail', item: FileItem): void;
  (e: 'rename', item: FileItem, newName: string): void;
  (e: 'delete', item: FileItem): void;
  (e: 'deleteSelection'): void;
  (e: 'metadataLookup', item: FileItem): void;
  (e: 'editRules', item: FileItem): void;
  (e: 'rulesApplied'): void;
  (e: 'scrollPositionChange', stateKey: string, scrollTop: number): void;
}>();

const { itemTypes } = useItemTypes();
const { show: showToast } = useToast();
const { contextMenuRef, contextMenu, showContextMenu, hideContextMenu } = useContextMenu<FileItem>();
// 樣板的字串 ref 會在執行時綁定選單元素。
void contextMenuRef;
const {
  getDbItem,
  getIcon,
  getItemType,
  getTypeColor,
  loadThumbUrl,
  loadThumbFallbackUrl,
  canLoadArchivePageCount,
  loadArchivePageCount,
  logThumbDebug,
  onImgError,
} = useThumbnailLoader();

// IPC-based thumbnail loading (same approach as FileExplorerTable)
const thumbUrls = reactive(new Map<string, string>());
const thumbSignatures = new Map<string, string>();
const thumbLoading = new Set<string>();
const queuedThumbs = new Set<string>();
const thumbQueue: FileItem[] = [];
let activeThumbLoads = 0;
const MAX_THUMB_LOADS = 6;
const archivePageCounts = reactive(new Map<string, number | null>());
const archivePageCountLoading = new Set<string>();
const queuedArchivePageCounts = new Set<string>();
const archivePageCountQueue: FileItem[] = [];
let activeArchivePageCountLoads = 0;
const MAX_ARCHIVE_PAGE_COUNT_LOADS = 4;

const outerRef = ref<HTMLElement | null>(null);
const cardRefs = ref<Record<string, any>>({});
const virtualItems = computed(() => props.items);
const infoHeight = computed(() => gridInfoHeight(props.density));
const virtualGrid = useVirtualGrid(virtualItems, outerRef, {
  gap: 14, paddingInline: 4, overscanRows: 2,
  coverSize: () => props.coverSize, infoHeight: () => infoHeight.value,
});
const virtualColumnCount = virtualGrid.columnCount;
const virtualRowHeight = virtualGrid.rowHeight;
const virtualVisibleItems = virtualGrid.visibleItems;
const virtualTopSpacerHeight = virtualGrid.topSpacerHeight;
const virtualBottomSpacerHeight = virtualGrid.bottomSpacerHeight;

const getThumbSignature = (item: FileItem): string => {
  const dbItem = getDbItem(item, props.itemByPath);
  return [
    pathKey(item.path),
    item.fileSize ?? '',
    item.modifiedTime ?? '',
    dbItem?.id ?? '',
    dbItem?.fileModifiedAt ?? '',
    dbItem?.coverCachePath ?? '',
    dbItem?.fingerprint ?? '',
  ].join('|');
};

const cardElements = new Map<string, { el: Element; item: FileItem }>();
const observedCards = new Map<Element, string>();
let currentItemPaths = new Set<string>();
let thumbObserver: IntersectionObserver | null = null;

const normalizeScrollTop = (value: number): number => (
  Number.isFinite(value) && value > 0 ? Math.floor(value) : 0
);

const restoreScrollTop = () => {
  if (!outerRef.value) return;
  const nextScrollTop = normalizeScrollTop(props.initialScrollTop ?? 0);
  virtualGrid.setScrollTop(nextScrollTop);
  if (outerRef.value.scrollTop !== nextScrollTop) outerRef.value.scrollTop = nextScrollTop;
};

const resetObserverAndRestoreScroll = () => {
  nextTick(() => {
    restoreScrollTop();
    resetObserver();
    requestAnimationFrame(() => {
      restoreScrollTop();
      resetObserver();
    });
  });
};

const restoreScrollPosition = (index?: number) => {
  const outer = outerRef.value;
  if (index !== undefined && outer?.clientHeight) {
    virtualGrid.updateContainerMetrics(outer);
    const row = Math.floor(index / virtualColumnCount.value);
    outer.scrollTop = revealRowTop(row, virtualRowHeight.value, outer.clientHeight, outer.scrollTop);
    virtualGrid.setScrollTop(outer.scrollTop);
    resizeAnchor = index;
    resizedScrollTop = outer.scrollTop;
    emitCurrentScrollPosition();
    return;
  }
  resetObserverAndRestoreScroll();
};

// Reuse the item (not the rounded row) across a continuous slider drag.
let resizeAnchor: number | null = null;
let resizedScrollTop = -1;
const handleOuterScroll = (event: Event) => {
  if ((event.target as HTMLElement).scrollTop !== resizedScrollTop) resizeAnchor = null;
  virtualGrid.setScrollTop((event.target as HTMLElement).scrollTop);
  if (!props.scrollStateKey) return;
  emit('scrollPositionChange', props.scrollStateKey, (event.target as HTMLElement).scrollTop);
};

const emitCurrentScrollPosition = (stateKey = props.scrollStateKey) => {
  if (!stateKey) return;
  emit('scrollPositionChange', stateKey, outerRef.value?.scrollTop ?? 0);
};

const captureScrollPosition = () => {
  emitCurrentScrollPosition();
};

const loadThumb = async (item: FileItem) => {
  const path = item.path;
  const requestSignature = getThumbSignature(item);
  if (thumbUrls.has(path) || thumbLoading.has(path) || item.isDir) return;
  thumbLoading.add(path);
  try {
    const url = await loadThumbUrl(item, props.itemByPath);
    const currentItem = props.items.find(candidate => candidate.path === path);
    if (url && currentItemPaths.has(path) && currentItem && getThumbSignature(currentItem) === requestSignature) {
      thumbUrls.set(path, url);
    }
  } finally {
    thumbLoading.delete(path);
    const currentItem = props.items.find(candidate => candidate.path === path);
    if (currentItem && getThumbSignature(currentItem) !== requestSignature) enqueueThumb(currentItem);
  }
};

const handleImgError = async (item: FileItem) => {
  const requestSignature = getThumbSignature(item);
  onImgError(item.path);
  const failedUrl = thumbUrls.get(item.path);
  logThumbDebug('img.error.grid', {
    path: item.path,
    name: item.name,
    url: failedUrl,
  });
  if (failedUrl?.startsWith('data:')) return;
  const fallbackUrl = await loadThumbFallbackUrl(item, props.itemByPath);
  if (fallbackUrl && currentItemPaths.has(item.path) && getThumbSignature(item) === requestSignature) {
    thumbUrls.set(item.path, fallbackUrl);
    logThumbDebug('img.fallback.grid', {
      path: item.path,
      name: item.name,
      fallbackKind: fallbackUrl.startsWith('data:') ? 'base64' : 'url',
    });
  }
};

const pumpThumbQueue = () => {
  while (activeThumbLoads < MAX_THUMB_LOADS && thumbQueue.length > 0) {
    const item = thumbQueue.shift();
    if (!item) continue;
    queuedThumbs.delete(item.path);

    if (thumbUrls.has(item.path) || thumbLoading.has(item.path) || item.isDir) {
      continue;
    }

    activeThumbLoads++;
    loadThumb(item).finally(() => {
      activeThumbLoads--;
      pumpThumbQueue();
    });
  }
};

const enqueueThumb = (item: FileItem) => {
  if (item.isDir || thumbUrls.has(item.path) || thumbLoading.has(item.path) || queuedThumbs.has(item.path)) return;
  queuedThumbs.add(item.path);
  thumbQueue.push(item);
  pumpThumbQueue();
};

const shouldLoadThumb = (item: FileItem) =>
  !item.isDir && !thumbUrls.has(item.path) && !thumbLoading.has(item.path);

const shouldLoadArchivePageCount = (item: FileItem) =>
  props.density === 'organize' && canLoadArchivePageCount(item)
  && !archivePageCounts.has(item.path)
  && !archivePageCountLoading.has(item.path);

const loadArchivePageCountForItem = async (item: FileItem) => {
  const path = item.path;
  const requestSignature = getThumbSignature(item);
  if (!shouldLoadArchivePageCount(item)) return;
  archivePageCountLoading.add(path);
  try {
    const count = await loadArchivePageCount(item);
    const currentItem = props.items.find(candidate => candidate.path === path);
    if (currentItem && currentItemPaths.has(path) && getThumbSignature(currentItem) === requestSignature) {
      archivePageCounts.set(path, count);
    }
  } finally {
    archivePageCountLoading.delete(path);
    const currentItem = props.items.find(candidate => candidate.path === path);
    if (currentItem && getThumbSignature(currentItem) !== requestSignature) enqueueArchivePageCount(currentItem);
  }
};

const pumpArchivePageCountQueue = () => {
  while (activeArchivePageCountLoads < MAX_ARCHIVE_PAGE_COUNT_LOADS && archivePageCountQueue.length > 0) {
    const item = archivePageCountQueue.shift();
    if (!item) continue;
    queuedArchivePageCounts.delete(item.path);

    if (!shouldLoadArchivePageCount(item)) {
      continue;
    }

    activeArchivePageCountLoads++;
    loadArchivePageCountForItem(item).finally(() => {
      activeArchivePageCountLoads--;
      pumpArchivePageCountQueue();
    });
  }
};

const enqueueArchivePageCount = (item: FileItem) => {
  if (!shouldLoadArchivePageCount(item) || queuedArchivePageCounts.has(item.path)) return;
  queuedArchivePageCounts.add(item.path);
  archivePageCountQueue.push(item);
  pumpArchivePageCountQueue();
};

const observeCard = (el: Element, item: FileItem) => {
  if (!shouldLoadThumb(item) && !shouldLoadArchivePageCount(item)) return;
  observedCards.set(el, item.path);
  thumbObserver?.observe(el);
};

const registerCard = (el: Element | null, item: FileItem) => {
  const existing = cardElements.get(item.path);
  if (existing) {
    thumbObserver?.unobserve(existing.el);
    observedCards.delete(existing.el);
    cardElements.delete(item.path);
  }

  if (!el) {
    delete cardRefs.value[item.path];
    return;
  }
  cardElements.set(item.path, { el, item });
  if (!item.isDir) observeCard(el, item);
};

const resetObserver = () => {
  thumbObserver?.disconnect();
  thumbObserver = null;
  observedCards.clear();

  if (!outerRef.value) return;
  thumbObserver = new IntersectionObserver(
    entries => {
      entries.forEach(entry => {
        if (!entry.isIntersecting) return;
        const path = observedCards.get(entry.target);
        const item = path ? cardElements.get(path)?.item : null;
        if (!item) return;
        enqueueThumb(item);
        enqueueArchivePageCount(item);
        thumbObserver?.unobserve(entry.target);
        observedCards.delete(entry.target);
      });
    },
    {
      root: outerRef.value,
      rootMargin: '800px 0px',
      threshold: 0.01,
    }
  );

  cardElements.forEach(({ el, item }) => observeCard(el, item));
};

watch(() => ({ items: props.items, itemByPath: props.itemByPath }), ({ items }) => {
  const livePaths = new Set(items.map(item => item.path));
  currentItemPaths = livePaths;
  const liveSignatures = new Map(items.map(item => [item.path, getThumbSignature(item)]));
  for (const [path, signature] of liveSignatures) {
    if (thumbSignatures.get(path) !== signature) {
      thumbUrls.delete(path);
      archivePageCounts.delete(path);
    }
  }
  thumbSignatures.clear();
  liveSignatures.forEach((signature, path) => thumbSignatures.set(path, signature));
  Array.from(thumbUrls.keys()).forEach(path => {
    if (!livePaths.has(path)) thumbUrls.delete(path);
  });
  Array.from(archivePageCounts.keys()).forEach(path => {
    if (!livePaths.has(path)) archivePageCounts.delete(path);
  });
  Array.from(cardElements.keys()).forEach(path => {
    if (!livePaths.has(path)) cardElements.delete(path);
  });
  Object.keys(cardRefs.value).forEach(path => {
    if (!livePaths.has(path)) delete cardRefs.value[path];
  });

  thumbQueue.splice(0, thumbQueue.length);
  queuedThumbs.clear();
  archivePageCountQueue.splice(0, archivePageCountQueue.length);
  queuedArchivePageCounts.clear();
  resetObserverAndRestoreScroll();
}, { immediate: true });

watch(() => props.scrollStateKey, (_nextKey, previousKey) => {
  resizeAnchor = null;
  emitCurrentScrollPosition(previousKey);
  resetObserverAndRestoreScroll();
});

// Retain the first visible item when changing cover size or information density.
watch([virtualColumnCount, virtualRowHeight], ([cols, pitch], [previousCols, previousPitch]) => {
  const outer = outerRef.value;
  if (!outer?.clientWidth || !outer.scrollTop) return;
  resizeAnchor ??= Math.floor(outer.scrollTop / previousPitch) * previousCols;
  const next = Math.floor(resizeAnchor / cols) * pitch;
  virtualGrid.setScrollTop(next);
  nextTick(() => {
    outer.scrollTop = next;
    resizedScrollTop = outer.scrollTop;
    emitCurrentScrollPosition();
  });
});
watch(() => props.density, () => nextTick(resetObserver));
onMounted(resetObserverAndRestoreScroll);
onBeforeUnmount(() => {
  emitCurrentScrollPosition();
});
defineExpose({ restoreScrollPosition, captureScrollPosition });
onUnmounted(() => {
  thumbObserver?.disconnect();
  thumbSignatures.clear();
  cardElements.clear();
  observedCards.clear();
  thumbQueue.splice(0, thumbQueue.length);
  queuedThumbs.clear();
  archivePageCountQueue.splice(0, archivePageCountQueue.length);
  queuedArchivePageCounts.clear();
});

const { applyRulesForItem } = useFolderRuleActions(
  () => props.itemByPath,
  () => itemTypes.value,
  showToast,
  hideContextMenu,
  () => emit('rulesApplied')
);

const selectedSet = computed(() => new Set(props.selectedPaths));
const isSelected = (item: FileItem) => selectedSet.value.has(item.path);
const canRead = (item: FileItem) => isReadableFileItem(item, getDbItem(item, props.itemByPath));

const handleKeydown = (event: KeyboardEvent) => {
  if (event.target !== outerRef.value || !props.items.length) return;
  const idx = props.items.findIndex(item => item.path === props.selectedItemPath);
  const cols = virtualColumnCount.value;
  const moves: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -cols, ArrowDown: cols };
  const delta = moves[event.key];
  if (typeof delta === 'number') {
    event.preventDefault();
    const next = idx < 0 ? 0 : Math.max(0, Math.min(idx + delta, props.items.length - 1));
    const item = props.items[next];
    emit('click', item, new MouseEvent('click', { shiftKey: event.shiftKey }));
    // The user may have scrolled far enough that the focused row is unmounted.
    if (outerRef.value && !cardElements.has(item.path)) {
      outerRef.value.scrollTop = Math.floor(next / cols) * virtualRowHeight.value;
      virtualGrid.setScrollTop(outerRef.value.scrollTop);
    }
    nextTick(() => cardElements.get(item.path)?.el.scrollIntoView({ block: 'nearest' }));
  } else if (idx >= 0 && event.key === 'Enter') {
    event.preventDefault();
    emit('dblclick', props.items[idx]);
  } else if (idx >= 0 && event.key === 'Delete' && !event.repeat) {
    event.preventDefault();
    if (props.selectedPaths.length > 1) emit('deleteSelection');
    else emit('delete', props.items[idx]);
  }
};

const startRenameCtx = () => {
  const item = contextMenu.value.item;
  if (!item) return;
  cardRefs.value[item.path]?.startRename();
  hideContextMenu();
};
</script>

<template>
  <div class="thumb-grid-outer" ref="outerRef" tabindex="0" role="listbox" aria-label="封面" aria-multiselectable="true" @keydown="handleKeydown" @scroll.passive="handleOuterScroll" @contextmenu.prevent>
    <div class="thumb-grid-spacer" :style="{ height: virtualTopSpacerHeight + 'px' }" aria-hidden="true"></div>
    <div
      class="thumb-grid"
      :style="{
        gridTemplateColumns: `repeat(${virtualColumnCount}, minmax(0, 1fr))`,
        '--thumb-cell-height': `${virtualRowHeight - 14}px`,
        '--thumb-info-height': infoHeight + 'px',
      }"
    >
      <div
        v-for="item in virtualVisibleItems"
        :key="item.path"
        :ref="el => registerCard(el as Element | null, item)"
        class="thumb-grid-cell"
        @contextmenu.prevent="showContextMenu($event, item)"
      >
        <ThumbnailCard
          :ref="el => { if (el) cardRefs[item.path] = el }"
          :item="item"
          :dbItem="getDbItem(item, itemByPath) ?? undefined"
          :isSelected="isSelected(item)"
          :density="density"
          :class="{ current: item.path === selectedItemPath }"
          :coverUrl="thumbUrls.get(item.path) ?? null"
          :showCover="!!thumbUrls.get(item.path)"
          :icon="getIcon(item, itemByPath)"
          :typeLabel="getItemType(item, itemByPath)"
          :typeColor="getTypeColor(item, itemByPath)"
          :searchQuery="searchQuery"
          :pageCount="archivePageCounts.get(item.path) ?? null"
          :showOpenCount="showOpenCount"
          :openCount="getDbItem(item, itemByPath)?.openCount ?? 0"
          @click="emit('click', item, $event)"
          @dblclick="emit('dblclick', item)"
          @showDetails="emit('showDetails', item)"
          @contextmenu="showContextMenu($event, item)"
          @rename="emit('rename', item, $event)"
          @imgError="handleImgError(item)"
        />
      </div>
    </div>
    <div class="thumb-grid-spacer" :style="{ height: virtualBottomSpacerHeight + 'px' }" aria-hidden="true"></div>
  </div>

  <Teleport to="body">
    <div
      v-if="contextMenu.visible"
      ref="contextMenuRef"
      class="context-menu surface-popover"
      :style="{ top: contextMenu.y + 'px', left: contextMenu.x + 'px' }"
      @click.stop @contextmenu.prevent.stop
    >
      <button v-if="contextMenu.item?.isDir" class="ctx-item" @click="emit('dblclick', contextMenu.item!); hideContextMenu()">進入資料夾</button>
      <button class="ctx-item" :disabled="isRandomOpening || !items.length" title="從目前顯示的檔案與資料夾中隨機開啟" @click="hideContextMenu(); emit('randomOpen')">隨機開啟一個項目</button>
      <button v-if="contextMenu.item && canRead(contextMenu.item)" class="ctx-item" @click="emit('read', contextMenu.item!); hideContextMenu()">開啟閱讀模式</button>
      <button class="ctx-item" @click="emit('showDetails', contextMenu.item!); hideContextMenu()">查看詳情</button>
      <div class="ctx-divider"></div>
      <button class="ctx-item" @click="emit('detail', contextMenu.item!); hideContextMenu()">{{ contextMenu.item?.isDir ? '編輯標籤與備註…' : '編輯標籤…' }}</button>
      <button class="ctx-item" @click="emit('metadataLookup', contextMenu.item!); hideContextMenu()">查詢網路標籤…</button>
      <button class="ctx-item" @click="applyRulesForItem(contextMenu.item!)">套用標籤規則</button>
      <button class="ctx-item" @click="emit('editRules', contextMenu.item!); hideContextMenu()">編輯標籤規則…</button>
      <div class="ctx-divider"></div>
      <button class="ctx-item" @click="startRenameCtx">重新命名</button>
      <button class="ctx-item ctx-danger" @click="emit('delete', contextMenu.item!); hideContextMenu()">移至資源回收筒</button>
    </div>
  </Teleport>
</template>

<style scoped>
.thumb-grid-outer {
  width: 100%;
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-anchor: none;
  padding: 14px 2px 24px;
  box-sizing: border-box;
  background: var(--surface-canvas);
  container-type: inline-size;
}

.thumb-grid-outer:focus-visible :deep(.thumb-card.current .thumb-cover) {
  outline-offset: 2px;
  outline: 2px dashed var(--accent);
}

.thumb-grid-outer::-webkit-scrollbar { width: 8px; }
.thumb-grid-outer::-webkit-scrollbar-thumb {
  background: var(--bg-overlay-strong);
  border-radius: 10px;
}

.thumb-grid-spacer {
  width: 100%;
  flex: none;
  pointer-events: none;
}

.thumb-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
  grid-auto-rows: var(--thumb-cell-height, auto);
  align-items: stretch;
}

.thumb-grid-cell {
  height: var(--thumb-cell-height, auto);
  min-height: 0;
}

.thumb-grid-cell :deep(.thumb-card) {
  height: 100%;
}

.context-menu {
  position: fixed;
  z-index: 9999;
  padding: 5px;
  min-width: 190px;
  max-height: calc(100vh - 16px);
  overflow-y: auto;
}
.ctx-item {
  display: block;
  width: 100%;
  min-height: 34px;
  padding: 7px 12px;
  background: transparent;
  border: none;
  color: var(--text-primary);
  font-size: 0.9rem;
  text-align: left;
  cursor: pointer;
  border-radius: var(--radius-sm);
  transition: background 0.15s;
}
.ctx-item:hover { background: var(--bg-overlay-strong); }
.ctx-item:disabled { opacity: 0.5; cursor: not-allowed; }
.ctx-divider { height: 1px; background: var(--border-default); margin: 3px 4px; }
.ctx-danger { color: var(--color-danger); }
.ctx-danger:hover { background: var(--color-danger-bg-subtle); color: var(--color-danger); }
</style>
