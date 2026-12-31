<script setup lang="ts">
import { useMarqueeSelection } from '../composables/useMarqueeSelection'
import { useTagVisibility } from '../composables/useTagVisibility'
const showTags = useTagVisibility()
import { ref, computed, reactive, nextTick, onBeforeUnmount, onMounted, onUnmounted, watch } from 'vue';
import { type Item, type FileItem } from '../api';
import { formatSize } from '../utils/format';
import { useItemTypes } from '../composables/useItemTypes';
import { revealRowTop } from '../composables/useGalleryViewState';
import { ITEM_CATEGORIES_ENABLED } from '../featureFlags';
import { useToast } from '../composables/useToast';
import { useVirtualScroll } from '../composables/useVirtualScroll';
import { useContextMenu } from '../composables/useContextMenu';
import { useThumbnailLoader } from '../composables/useThumbnailLoader';
import { useFolderRuleActions } from '../composables/useFolderRuleActions';
import { useFileExplorerColumns } from '../composables/useFileExplorerColumns';
import { isReadableFileItem } from '../utils/readableItem';

import { useFileTargets } from '../composables/useFileTargets';
import type { View } from '../utils/explorer';
import { displayName } from '../utils/explorer';
import { showExtensions } from '../composables/useExplorer';

const props = defineProps<{
  view: View;
  searchOnly: boolean;
  dir: string | null;
  items: FileItem[];
  itemByPath: Map<string, Item>;
  selectedItemPath: string | null;
  selectedPaths: string[];
  frequentMode?: boolean;
  searchQuery?: string;
  sortBy: 'name' | 'size' | 'date';
  sortDir: 'asc' | 'desc';
  scrollStateKey?: string;
  initialScrollTop?: number;
  isRandomOpening?: boolean;
}>();

const emit = defineEmits<{
  (e: 'action', action: string, item: FileItem): void;
  (e: 'openTab', path: string): void;
  (e: 'dropApplied'): void;
  (e: 'boxSelect', paths: string[]): void;
  (e: 'click', item: FileItem, event: MouseEvent): void;
  (e: 'dblclick', item: FileItem): void;
  (e: 'randomOpen'): void;
  (e: 'read', item: FileItem): void;
  (e: 'showDetails', item: FileItem): void;
  (e: 'detail', item: FileItem): void;
  (e: 'rename', item: FileItem, newName: string): void;
  (e: 'delete', item: FileItem): void;
  (e: 'deleteSelection'): void;
  (e: 'sort', col: 'name' | 'size' | 'date'): void;
  (e: 'editRules', item: FileItem): void;
  (e: 'folderRules', path: string): void;
  (e: 'rebuild', path: string): void;
  (e: 'rulesApplied'): void;
  (e: 'scrollPositionChange', stateKey: string, scrollTop: number): void;
}>();

const ROW_HEIGHT = 34;
const BUFFER = 15;

// Context menu
const { contextMenuRef, contextMenu, showContextMenu, hideContextMenu } = useContextMenu<FileItem>();
// 樣板的字串 ref 會在執行時綁定選單元素。
void contextMenuRef;

// Inline rename
const editingPath = ref<string | null>(null);
const editName = ref('');

const startRename = () => {
  if (!contextMenu.value.item) return;
  editingPath.value = contextMenu.value.item.path;
  editName.value = contextMenu.value.item.name;
  hideContextMenu();
  nextTick(() => {
    const input = outerRef.value?.querySelector<HTMLInputElement>('.rename-input');
    input?.focus();
    input?.select();
  });
};

const startRenameForItem = (item: FileItem) => {
  editingPath.value = item.path;
  editName.value = item.name;
  nextTick(() => {
    const input = outerRef.value?.querySelector<HTMLInputElement>('.rename-input');
    input?.focus();
    input?.select();
  });
};

const commitRename = (item: FileItem) => {
  const newName = editName.value.trim();
  if (newName && newName !== item.name) emit('rename', item, newName);
  editingPath.value = null;
};

const cancelRename = () => { editingPath.value = null; };

onMounted(() => {
  if (outerRef.value) {
    outerRef.value.addEventListener('keydown', handleKeydown);
  }
});

onUnmounted(() => {
  outerRef.value?.removeEventListener('keydown', handleKeydown);
});

watch(() => props.selectedItemPath, () => {
  if (box.value) return;
  const idx = currentIndex.value;
  if (idx < 0) return;
  nextTick(() => scrollToIndex(idx));
});

// The gallery already orders this result. Re-sorting locally would break
// frequent mode, cross-page ordering and the Shift range anchor.
const sortedItems = computed(() => props.items);

const {
  outerRef,
  scrollTop,
  visibleItems,
  topSpacerHeight,
  bottomSpacerHeight,
  scrollToIndex,
  restoreScrollTop,
} = useVirtualScroll(sortedItems, ROW_HEIGHT, BUFFER, {
  getInitialScrollTop: () => props.initialScrollTop ?? 0,
  onScrollTopChange: nextScrollTop => {
    if (props.scrollStateKey) emit('scrollPositionChange', props.scrollStateKey, nextScrollTop);
  },
});

const restoreScrollPosition = (index?: number) => {
  const outer = outerRef.value;
  if (index !== undefined && outer?.clientHeight) {
    const header = outer.querySelector('thead')?.offsetHeight ?? 0;
    outer.scrollTop = revealRowTop(index, ROW_HEIGHT, outer.clientHeight - header, outer.scrollTop);
    scrollTop.value = outer.scrollTop;
    emitCurrentScrollPosition();
    return;
  }
  restoreScrollTop();
  nextTick(restoreScrollTop);
  requestAnimationFrame(restoreScrollTop);
};

const emitCurrentScrollPosition = (stateKey = props.scrollStateKey) => {
  if (!stateKey) return;
  emit('scrollPositionChange', stateKey, outerRef.value?.scrollTop ?? scrollTop.value);
};

const captureScrollPosition = () => {
  emitCurrentScrollPosition();
};

watch(() => props.scrollStateKey, (_nextKey, previousKey) => {
  emitCurrentScrollPosition(previousKey);
  nextTick(restoreScrollTop);
});

onBeforeUnmount(() => {
  emitCurrentScrollPosition();
});



const currentIndex = computed(() => {
  if (!props.selectedItemPath) return -1;
  return sortedItems.value.findIndex(i => i.path === props.selectedItemPath);
});

const navigateTo = (idx: number, shiftKey: boolean) => {
  const item = sortedItems.value[idx];
  if (!item) return;
  emit('click', item, new MouseEvent('click', { shiftKey }));
  nextTick(() => scrollToIndex(idx));
};

const handleKeydown = (e: KeyboardEvent) => {
  if (editingPath.value || (e.target as Element)?.closest('button, input, select, textarea')) return;
  const len = sortedItems.value.length;
  if (!len) return;

  if (e.key === 'ArrowDown') {
    e.preventDefault();
    navigateTo(Math.min(currentIndex.value + 1, len - 1), e.shiftKey);
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    navigateTo(Math.max(currentIndex.value - 1, 0), e.shiftKey);
  } else if (e.key === 'Enter') {
    e.preventDefault();
    const item = sortedItems.value[currentIndex.value];
    if (item) emit('dblclick', item);
  } else if (e.key === 'Delete' && !e.repeat) {
    e.preventDefault();
    const item = sortedItems.value[currentIndex.value];
    if (props.selectedPaths.length > 1) emit('deleteSelection');
    else if (item) emit('delete', item);
  } else if (e.key === 'F2') {
    e.preventDefault();
    const item = sortedItems.value[currentIndex.value];
    if (item) startRenameForItem(item);
  } else if (e.key === 'Escape') {
    e.preventDefault();
    hideContextMenu();
  }
};

// Thumbnail loading
const thumbUrls = reactive(new Map<string, string>());
const thumbLoading = new Set<string>();
const queuedThumbs = new Set<string>();
const thumbQueue: FileItem[] = [];
let activeThumbLoads = 0;
const MAX_THUMB_LOADS = 6;
const {
  getDbItem,
  loadThumbUrl,
  loadThumbFallbackUrl,
  logThumbDebug,
  onImgError,
} = useThumbnailLoader();

const thumbSignatures = new Map<string, string>();
function thumbSignature(item: FileItem) {
  const record = getDbItem(item, props.itemByPath);
  return [record?.managed, record?.coverCachePath, item.modifiedSeconds, item.fileSize, item.settling, props.searchOnly].join('|');
}
const loadThumb = async (item: FileItem) => {
  const signature = thumbSignature(item);
  const path = item.path;
  if (thumbUrls.has(path) || thumbLoading.has(path)) return;
  thumbLoading.add(path);
  try {
    const url = await loadThumbUrl(item, props.itemByPath, 32, props.searchOnly);
    if (url && thumbSignatures.get(path) === signature) thumbUrls.set(path, url);
  } finally {
    thumbLoading.delete(path);
    if (thumbSignatures.get(path) !== signature) {
      const current = visibleItems.value.find(file => file.path === path);
      if (current) enqueueThumb(current);
    }
  }
};

const pumpThumbQueue = () => {
  while (activeThumbLoads < MAX_THUMB_LOADS && thumbQueue.length > 0) {
    const item = thumbQueue.shift();
    if (!item) continue;
    queuedThumbs.delete(item.path);
    if (thumbUrls.has(item.path) || thumbLoading.has(item.path)) continue;
    activeThumbLoads++;
    loadThumb(item).finally(() => {
      activeThumbLoads--;
      pumpThumbQueue();
    });
  }
};

const enqueueThumb = (item: FileItem) => {
  if (!props.view.columns.includes('thumb') || props.searchOnly) return;
  if (thumbUrls.has(item.path) || thumbLoading.has(item.path) || queuedThumbs.has(item.path)) return;
  queuedThumbs.add(item.path);
  thumbQueue.push(item);
  pumpThumbQueue();
};

const handleImgError = async (item: FileItem, event: Event) => {
  onImgError(item.path);
  const failedUrl = thumbUrls.get(item.path);
  logThumbDebug('img.error.table', {
    path: item.path,
    name: item.name,
    url: failedUrl,
    eventType: event.type,
  });
  if (failedUrl?.startsWith('data:')) return;
  const fallbackUrl = await loadThumbFallbackUrl(item, props.itemByPath);
  if (fallbackUrl) {
    thumbUrls.set(item.path, fallbackUrl);
    logThumbDebug('img.fallback.table', {
      path: item.path,
      name: item.name,
      fallbackKind: fallbackUrl.startsWith('data:') ? 'base64' : 'url',
    });
  }
};

watch([visibleItems, () => props.view.columns, () => props.itemByPath, () => props.searchOnly], ([items]) => {
  const visible = new Set(items.map(item => item.path));
  for (const path of thumbSignatures.keys()) {
    if (!visible.has(path)) {
      thumbSignatures.delete(path);
      thumbUrls.delete(path);
    }
  }
  for (const item of items) {
    const signature = thumbSignature(item);
    if (thumbSignatures.get(item.path) !== signature) thumbUrls.delete(item.path);
    thumbSignatures.set(item.path, signature);
  }
  thumbQueue.length = 0;
  queuedThumbs.clear();
  items.forEach(item => enqueueThumb(item));
}, { immediate: true });

const { getTypeConfig, itemTypes } = useItemTypes();
const { show: showToast } = useToast();
const { applyRulesForItem } = useFolderRuleActions(
  () => props.itemByPath,
  () => itemTypes.value,
  showToast,
  hideContextMenu,
  () => emit('rulesApplied')
);

const getFileIcon = (item: FileItem): string => {
  const dbItem = getDbItem(item, props.itemByPath);
  if (item.isDir) {
    return '📁';
  }
  if (ITEM_CATEGORIES_ENABLED && dbItem?.category && dbItem.category !== 'default') {
    return getTypeConfig(dbItem.category).icon;
  }
  const ext = item.extension?.toLowerCase() ?? '';
  if (['jpg','jpeg','png','gif','webp','bmp'].includes(ext)) return '🖼️';
  if (['mp4','mkv','avi','mov','wmv'].includes(ext)) return '🎬';
  if (['zip','rar','7z','cbz','cbr'].includes(ext)) return '📦';
  if (ext === 'pdf') return '📄';
  if (['mp3','flac','wav','ogg'].includes(ext)) return '🎵';
  if (ext === 'exe') return '⚙️';
  if (['txt','md'].includes(ext)) return '📝';
  return '📄';
};

const getItemTags = (item: FileItem) => {
  return getDbItem(item, props.itemByPath)?.tags ?? [];
};

const selectedSet = computed(() => new Set(props.selectedPaths));
const isSelected = (item: FileItem): boolean => selectedSet.value.has(item.path);
const canRead = (item: FileItem): boolean => isReadableFileItem(item, getDbItem(item, props.itemByPath));

const highlightText = (text: string | null | undefined): string => {
  if (!text) return '';
  text = text.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;');
  const q = props.searchQuery?.trim();
  if (!q) return text;
  const escaped = q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return text.replace(new RegExp(`(${escaped})`, 'gi'), '<mark>$1</mark>');
};


const tableWidth = computed(() => {
  const widths: Record<string, number> = { thumb: 37, name: 180, date: 144, type: 86, size: 88, tags: 130 }
  return [...props.view.columns.filter(k=>showTags.value||k!=='tags'), 'name'].reduce((sum, key) => sum + (props.view.widths[key] || widths[key] || 0), 64)
})
const sortIcon = (col: string) => {
  if (props.frequentMode || props.sortBy !== col) return '';
  return props.sortDir === 'asc' ? '↑' : '↓';
};

const {
  visibleCols, width, resize,
  colPickerOpen,
  colPickerRef,
  toggleCol,
  colCount,
} = useFileExplorerColumns(() => props.view,()=>showTags.value);
// The template string ref resolves this setup binding at runtime.
void colPickerRef;
const { drag, hover, leave, drop, menu, over, hint } = useFileTargets(
  props, item => emit('click',item,new MouseEvent('click')),
  () => emit('dropApplied'), (action, item) => emit('action', action,item), applyRulesForItem, showContextMenu
);
const rename = (item: FileItem) => startRenameForItem(item);
defineExpose({ restoreScrollPosition, captureScrollPosition, rename });
const { box, startMarquee, suppressMarqueeClick } = useMarqueeSelection(
  props, paths => emit('boxSelect', paths), outer => {
    const table = outer.querySelector('table')!;
    return { top: table.tHead?.offsetHeight ?? 0, left: 0, width: table.offsetWidth,
      columns: 1, height: ROW_HEIGHT, inset: 0 };
  },
);
</script>

<template>
  <div class="vscroll-outer" ref="outerRef" tabindex="0"
    @pointerdown="startMarquee" @click.capture="suppressMarqueeClick" @dblclick.capture="suppressMarqueeClick">
    <table class="comic-table archive-table" :class="{ 'manual-columns': view.widths.name }" :style="{ minWidth: tableWidth + 'px' }">
      <thead class="sticky-header">
        <tr>
          <th v-if="visibleCols.has('thumb')" data-column="thumb" :style="width('thumb')" class="col-thumb"><i class="column-handle" @click.stop @pointerdown.stop.prevent="resize($event, 'thumb')"></i></th>
          <th data-column="name" :style="width('name')" class="col-name sortable" @click="emit('sort', 'name')">
            檔名 <span class="sort-icon">{{ sortIcon('name') }}</span>
          <i class="column-handle" @click.stop @pointerdown.stop.prevent="resize($event, 'name')"></i></th>
          <th v-if="visibleCols.has('type')" data-column="type" :style="width('type')" class="col-type">類型<i class="column-handle" @click.stop @pointerdown.stop.prevent="resize($event, 'type')"></i></th>
          <th v-if="visibleCols.has('tags')" data-column="tags" :style="width('tags')" class="col-tags">標籤<i class="column-handle" @click.stop @pointerdown.stop.prevent="resize($event, 'tags')"></i></th>
          <th v-if="visibleCols.has('size')" data-column="size" :style="width('size')" class="col-size sortable" @click="emit('sort', 'size')">
            大小 <span class="sort-icon">{{ sortIcon('size') }}</span>
          <i class="column-handle" @click.stop @pointerdown.stop.prevent="resize($event, 'size')"></i></th>
          <th v-if="visibleCols.has('date')" data-column="date" :style="width('date')" class="col-date sortable" @click="emit('sort', 'date')">
            日期 <span class="sort-icon">{{ sortIcon('date') }}</span>
          <i class="column-handle" @click.stop @pointerdown.stop.prevent="resize($event, 'date')"></i></th>
          <th class="col-settings" ref="colPickerRef">
            <button class="col-settings-btn" @click="colPickerOpen = !colPickerOpen" title="欄位顯示設定">⚙</button>
            <div v-if="colPickerOpen" class="col-picker-popup" @click.stop>
              <label><input type="checkbox" :checked="visibleCols.has('thumb')" @change="toggleCol('thumb')"> 縮圖</label>
              <label><input type="checkbox" :checked="visibleCols.has('type')" @change="toggleCol('type')"> 類型</label>
              <label v-if="showTags"><input type="checkbox" :checked="visibleCols.has('tags')" @change="toggleCol('tags')"> 標籤</label>
              <label><input type="checkbox" :checked="visibleCols.has('size')" @change="toggleCol('size')"> 大小</label>
              <label><input type="checkbox" :checked="visibleCols.has('date')" @change="toggleCol('date')"> 日期</label>
            </div>
          </th>
        </tr>
      </thead>
      <tbody>
        <tr v-if="topSpacerHeight > 0" class="spacer-row" :style="{ height: topSpacerHeight + 'px' }">
          <td :colspan="colCount"></td>
        </tr>
        <tr
          v-for="item in visibleItems"
          :key="item.path"
          :class="{ selected: isSelected(item), current: item.path === selectedItemPath }"
          :aria-selected="isSelected(item)"
          @click="emit('click', item, $event)"
          @dblclick="emit('dblclick', item)"
          draggable="true" :data-ctp-path="item.path" :data-ctp-dest="item.isDir ? item.path : undefined"
          :data-ctp-selected="isSelected(item)" :data-over="over===item.path"
          @dragstart="drag($event,item)" @dragover="hover($event,item)" @dragleave="leave" @drop="drop($event,item)"
          @auxclick.middle.stop.prevent="item.isDir && emit('openTab',item.path)"
          @contextmenu.prevent.stop="menu($event,item)"
        >
          <!-- Thumbnail -->
          <td v-if="visibleCols.has('thumb')" class="col-thumb">
            <div class="thumb-wrap">
              <img
                v-if="thumbUrls.get(item.path)"
                :src="thumbUrls.get(item.path)"
                class="thumb-img"
                draggable="false"
                @error="handleImgError(item, $event)"
              />
              <span v-else class="thumb-icon">{{ getFileIcon(item) }}</span>
            </div>
          </td>

          <!-- Name -->
          <td class="col-name">
            <div class="name-cell">
              <input
                v-if="editingPath === item.path"
                v-model="editName"
                class="rename-input"
                @keyup.enter="commitRename(item)"
                @keyup.escape="cancelRename"
                @blur="cancelRename"
                @click.stop
              />
              <span
                v-else
                class="file-title"
                :title="item.path"
                v-html="highlightText(displayName(item.name,item.isDir,showExtensions))"
              ></span>
              <span v-if="editingPath !== item.path" class="file-meta">
                <span v-if="item.extension" class="file-extension">{{ item.extension.toUpperCase() }}</span>
                <span class="compact-meta" :title="item.modifiedTime ?? ''">
                  {{ [visibleCols.has('size') && item.fileSize ? formatSize(item.fileSize) : '',
                    visibleCols.has('date') ? item.modifiedTime?.slice(0, 10) : ''].filter(Boolean).join(' · ') }}
                </span>
              </span>
            </div>
          </td>

          <td v-if="visibleCols.has('type')" class="col-type">{{item.isDir?'資料夾':item.extension?.toUpperCase() || '檔案'}}</td>
          <!-- Tags -->
          <td v-if="visibleCols.has('tags')" class="col-tags">
            <div class="tag-chips">
              <span
                v-for="tag in getItemTags(item).slice(0, 3)"
                :key="tag.id"
                class="mini-tag"
              >{{ tag.name }}</span>
              <span v-if="getItemTags(item).length > 3" class="tag-more">
                +{{ getItemTags(item).length - 3 }}
              </span>
            </div>
          </td>

          <!-- Size -->
          <td v-if="visibleCols.has('size')" class="col-size">{{ item.fileSize ? formatSize(item.fileSize) : '—' }}</td>

          <!-- Date -->
          <td v-if="visibleCols.has('date')" class="col-date" :title="item.modifiedTime ?? ''">{{ item.modifiedTime ?? '' }}</td>

          <!-- Settings spacer -->
          <td class="col-settings"></td>
        </tr>
        <tr v-if="bottomSpacerHeight > 0" class="spacer-row" :style="{ height: bottomSpacerHeight + 'px' }">
          <td :colspan="colCount"></td>
        </tr>
      </tbody>
    </table>
    <div v-if="box" class="selection-rectangle" :style="box" aria-hidden="true"></div>
  </div>

  <Teleport to="body">
    <div v-if="hint" class="drag-hint" role="status">{{ hint }}</div>
    <div
      v-if="contextMenu.visible"
      ref="contextMenuRef"
      class="context-menu surface-popover"
      :style="{ top: contextMenu.y + 'px', left: contextMenu.x + 'px' }"
      @click.stop
    >
      <button v-if="contextMenu.item?.isDir" class="ctx-item" @click="emit('dblclick', contextMenu.item!); hideContextMenu()">進入資料夾</button>
      <button class="ctx-item" :disabled="isRandomOpening || !items.length" title="從目前顯示的檔案與資料夾中隨機開啟" @click="hideContextMenu(); emit('randomOpen')">隨機開啟一個項目</button>
      <button v-if="contextMenu.item && canRead(contextMenu.item)" class="ctx-item" @click="emit('read', contextMenu.item!); hideContextMenu()">開啟閱讀模式</button>
      <button class="ctx-item" @click="emit('showDetails', contextMenu.item!); hideContextMenu()">預覽窗格</button>
      <div class="ctx-divider"></div>
      <button class="ctx-item" @click="emit('detail', contextMenu.item!); hideContextMenu()">{{ contextMenu.item?.isDir ? '編輯標籤…' : '編輯標籤…' }}</button>
      <template v-if="contextMenu.item?.isDir">
        <button class="ctx-item" @click="emit('folderRules', contextMenu.item!.path); hideContextMenu()">資料夾標籤套用規則設定…</button>
        <button class="ctx-item" @click="emit('rebuild', contextMenu.item!.path); hideContextMenu()">重建此目錄的標籤索引…</button>
      </template>
      <button class="ctx-item" @click="applyRulesForItem(contextMenu.item!)">套用標籤規則</button>
      <button class="ctx-item" @click="emit('editRules', contextMenu.item!); hideContextMenu()">編輯標籤規則…</button>
      <div class="ctx-divider"></div>
      <button class="ctx-item" @click="startRename">重新命名</button>
      <button class="ctx-item ctx-danger" @click="emit('delete', contextMenu.item!); hideContextMenu()">移至資源回收筒</button>
    </div>
  </Teleport>
</template>

<style scoped>
[data-over="true"] { outline: 2px solid var(--accent); outline-offset: -2px; }
.drag-hint { position: fixed; z-index: 1500; bottom: 42px; left: 50%; padding: 8px 12px; background: var(--surface-raised); color: var(--accent); border: 1px solid var(--accent-border); border-radius: 5px; pointer-events: none; }
.vscroll-outer {
  width: 100%;
  height: 100%; /* 改用 100% 配合父層 flex */
  overflow-y: auto;
  overflow-anchor: none;
  outline: none;
  background: transparent;
  border: 0;
  border-radius: 0;
  position: relative;
  isolation: isolate; /* 隔離 sticky-header stacking context，避免 row hit-test 穿透 */
}

.vscroll-outer::-webkit-scrollbar { width: 4px; }
.vscroll-outer::-webkit-scrollbar-thumb {
  background: var(--bg-overlay-strong);
  border-radius: 10px;
}

.comic-table {
  width: 100%;
  min-width: 420px;
  /* separate + 0 spacing 修復 sticky <th> 在 webkit/blink 下的 hit-test 漏洞，
     避免 hover 落到捲出畫面的 row 觸發其 :title tooltip */
  border-collapse: separate;
  border-spacing: 0;
  text-align: left;
  table-layout: fixed;
}

.comic-table th {
  box-sizing: border-box;
  white-space: nowrap;
  position: sticky;
  top: 0;
  background: var(--surface-canvas);
  background-clip: padding-box;
  height: 40px;
  padding: 0 12px;
  font-family: var(--font-mono);
  font-size: 12px;
  font-weight: 600;
  color: var(--content-muted);
  letter-spacing: normal;
  z-index: 50;
  border-bottom: 1px solid var(--border-strong);
}

.sticky-header {
  position: sticky;
  top: 0;
  z-index: 50;
  background: var(--surface-canvas);
}
.comic-table th.sortable { cursor: pointer; }
.comic-table th.sortable:hover { color: var(--text-primary); background: var(--bg-overlay-soft); }

.sort-icon { opacity: 0.8; }

.comic-table td {
  height: 34px;
  padding: 2px 7px;
  border-bottom: 1px solid var(--line-subtle);
  font-size: 0.875rem;
  line-height: 1.25;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  vertical-align: middle;
}

.comic-table tr { cursor: default; transition: background 0.15s; }
.comic-table tr:hover { background: var(--surface-hover); }
.comic-table tr.selected { background: var(--accent-bg-subtle) !important; }
.spacer-row td { padding: 0; border: none; }
.vscroll-outer:focus-visible tr.current { outline: 2px dashed var(--accent); outline-offset: -2px; }
.comic-table tr.selected td:first-child { box-shadow: inset 3px 0 0 var(--accent); }

/* Column widths */
.col-type { width: 86px; color: var(--content-secondary); text-overflow: ellipsis; overflow: hidden; }
/* Only the trailing cell absorbs unused space after a manual resize. */
.manual-columns th.col-settings { width: auto; text-align: right; }
.column-handle { position: absolute; inset: 0 0 0 auto; width: 12px; cursor: col-resize; touch-action: none; }
.column-handle::after { content: ''; position: absolute; inset: 8px 0 8px auto; width: 2px; border-radius: 2px; background: var(--content-muted); }
.column-handle:is(:hover, :active) { background: var(--accent-bg-subtle); }
.column-handle:is(:hover, :active)::after { width: 3px; background: var(--accent); }
.col-thumb    { width: 37px; min-width: 32px; padding: 3px; }
.col-name     { width: auto; }
.col-tags     { width: 22%; }
.col-size     { width: 88px; min-width: 64px; text-align: right; font-family: var(--font-mono); font-size: 11px; color: var(--text-tertiary); }
.col-date     { width: 144px; min-width: 100px; font-family: var(--font-mono); font-size: 11px; color: var(--text-tertiary); }
.col-settings { width: 64px; min-width: 56px; text-align: center; position: relative; padding: 4px; }

.col-settings-btn {
  background: transparent;
  border: none;
  color: var(--text-tertiary);
  font-size: 0.85rem;
  cursor: pointer;
  padding: 3px 6px;
  border-radius: 4px;
  line-height: 1;
  transition: color 0.15s, background 0.15s;
}
.col-settings-btn:hover { color: var(--text-primary); background: var(--bg-overlay-soft); }

.col-picker-popup {
  position: absolute;
  top: 100%;
  right: 0;
  z-index: 200;
  background: var(--bg-elevated);
  border: 1px solid var(--border-default);
  border-radius: 8px;
  padding: 8px 4px;
  min-width: 120px;
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.col-picker-popup label {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 12px;
  cursor: pointer;
  border-radius: 4px;
  font-size: 0.85rem;
  color: var(--text-primary);
  font-weight: normal;
  text-transform: none;
  letter-spacing: 0;
  transition: background 0.15s;
}
.col-picker-popup label:hover { background: var(--bg-overlay-soft); }
.col-picker-popup input[type="checkbox"] { accent-color: var(--accent); cursor: pointer; }

@container gallery (max-width: 680px) {
  .comic-table td, .comic-table th { padding-inline: 5px; }
  .col-date { width: 94px; }
  .col-settings { width: 55px; }
  .col-thumb { width: 42px; }
  .col-size { width: 72px; }
  .col-tags { width: 17%; }
}
.compact-meta { display: none; }
@container gallery (max-width: 540px) {
  .col-date, .col-size, .col-type, .file-extension { display: none; }
  .compact-meta { display: inline; }
  .col-tags { width: 24%; }
  .tag-chips .mini-tag { max-width: 100%; text-overflow: ellipsis; overflow: hidden; display: block; padding-inline: 4px; }
}

/* Thumbnail */
.thumb-wrap {
  width: 25px;
  height: 25px;
  border-radius: 3px;
  overflow: hidden;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.thumb-img {
  width: 100%;
  height: 100%;
  object-fit: contain;
}
.thumb-icon { font-size: 1.1rem; }

/* Name cell */
.name-cell {
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-height: 40px;
  overflow: hidden;
}
.file-title {
  width: fit-content;
  max-width: 100%;
  font-family: var(--font-jp);
  font-weight: 400;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.file-meta {
  font-family: var(--font-mono);
  font-size: 11px;
  line-height: 1.2;
  color: var(--content-secondary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* Tags */
.tag-chips { display: flex; gap: 4px; align-items: center; flex-wrap: nowrap; overflow: hidden; }

.mini-tag {
  font-family: var(--font-jp);
  font-size: 12px;
  padding: 2px 7px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  gap: 3px;
  white-space: nowrap;
  flex-shrink: 0;
  background: var(--accent-bg-subtle);
  border: 1px solid var(--accent-border);
  color: var(--accent);
}
.mini-tag::before {
  content: '';
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: currentColor;
  opacity: 0.6;
  flex-shrink: 0;
}
.tag-more { font-size: 0.72rem; color: var(--text-tertiary); flex-shrink: 0; }

/* Rename */
.rename-input {
  background: var(--bg-overlay-strong);
  border: 1px solid var(--accent);
  border-radius: 4px;
  color: var(--text-primary);
  font-size: 0.92rem;
  padding: 2px 6px;
  outline: none;
  width: 100%;
}

/* Context menu */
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

:deep(mark) {
  background: var(--color-warning-bg-subtle);
  color: var(--text-primary);
  border-radius: 2px;
  padding: 0 1px;
}
.name-cell .file-meta { display: none; }
</style>
