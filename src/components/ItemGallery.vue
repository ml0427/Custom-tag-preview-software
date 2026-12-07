<script setup lang="ts">
import { ref, computed, nextTick, onMounted, watch, onUnmounted } from 'vue';
import { api, type Item, type FileItem, type Tag } from '../api';
import PreviewPane from './PreviewPane.vue';
import FileExplorerTable from './FileExplorerTable.vue';
import ThumbnailGridView from './ThumbnailGridView.vue';
import ComicSlideReader from './ComicSlideReader.vue';
import GalleryToolbar from './GalleryToolbar.vue';
import GalleryInfoBar from './GalleryInfoBar.vue';
import MetadataLookupModal from './MetadataLookupModal.vue';
import AppIcon from './AppIcon.vue';
import { useToast } from '../composables/useToast';
import { useRenameTagSync } from '../composables/useRenameTagSync';
import { useGalleryData } from '../composables/useGalleryData';
import { useGallerySelection } from '../composables/useGallerySelection';
import { buildGalleryScrollContextKey, useGalleryViewState } from '../composables/useGalleryViewState';
import { useGalleryPreviewResize } from '../composables/useGalleryPreviewResize';
import { useGalleryDetails } from '../composables/useGalleryDetails';
import { useRandomOpen } from '../composables/useRandomOpen';
import { useItemTypes } from '../composables/useItemTypes';
import { resolveEffectiveItemRuleSet } from '../utils/effectiveItemRules';
import { formatSize } from '../utils/format';
import { pathKey } from '../utils/pathKey';
import { isReadableArchiveItem, isReadableFileItem } from '../utils/readableItem';
import { openFileAndRecord, recordOpenForPath } from '../utils/openTracking';

const props = defineProps<{
  sourcePath: string | null;
  selectedTagId?: number | null;
  viewStateKey?: string;
  allTags: Tag[];
}>();

const emit = defineEmits<{
  (e: 'navigateDir', path: string): void;
  (e: 'jumpToTag', tagId: number): void;
  (e: 'openFileHealth'): void;
  (e: 'itemUpdated'): void;
  (e: 'itemDeleted'): void;
  (e: 'tagsChanged'): void;
  (e: 'editRules', ruleName?: string): void;
}>();

const { show: showToast, confirm: confirmDialog } = useToast();
const { syncTagsAfterRename } = useRenameTagSync();

const { sortBy, sortDir, viewMode, frequentMode, gallerySearch, getScrollTop, setScrollTop } = useGalleryViewState(
  props.viewStateKey ?? 'default'
);

// Gallery logic composable
const {
  itemsData,
  fileItems,
  isLoading,
  loadError,
  externalChanges,
  externalChangesReady,
  tagPage,
  tagTotalPages,
  itemByPath,
  filteredFileItems,
  loadAll,
  gotoTagPage,
} = useGalleryData(
  () => props.sourcePath,
  () => props.selectedTagId,
  () => gallerySearch.value,
  () => sortBy.value,
  () => sortDir.value,
  () => frequentMode.value
);

const scrollContextKey = computed(() => buildGalleryScrollContextKey({
  viewMode: viewMode.value,
  sourcePath: props.sourcePath,
  selectedTagId: props.selectedTagId,
  tagPage: tagPage.value,
  sortBy: sortBy.value,
  sortDir: sortDir.value,
  frequentMode: frequentMode.value,
  search: gallerySearch.value,
}));
const initialScrollTop = computed(() => getScrollTop(scrollContextKey.value));
const handleScrollPositionChange = (stateKey: string, scrollTop: number) => {
  if (readerItem.value) return;
  setScrollTop(stateKey, scrollTop);
};

const isBatchDeleting = ref(false);
const {
  selectedFileItemPath,
  selectedPaths,
  selectedItem,
  selectedItemsData,
  handleFileItemClick,
  clearMultiSelect,
  clearSelection,
  removeSelectedPath,
  selectPath,
} = useGallerySelection(filteredFileItems, itemByPath);

// Batch tag logic
type TagPickerMode = 'add' | 'remove' | null;
const tagPickerMode = ref<TagPickerMode>(null);
const tagPickerSearch = ref('');
const tagPickerSuggestions = ref<{ id: number; name: string }[]>([]);
const isBatchTagging = ref(false);
let tagDebounce: ReturnType<typeof setTimeout> | null = null;

const removableTags = computed(() => {
  const map = new Map<number, string>();
  selectedItemsData.value.forEach(item =>
    item.tags.forEach(t => map.set(t.id, t.name))
  );
  return [...map.entries()].map(([id, name]) => ({ id, name }));
});

const openTagPicker = (mode: 'add' | 'remove') => {
  tagPickerMode.value = mode;
  tagPickerSearch.value = '';
  tagPickerSuggestions.value = [];
};

const closeTagPicker = () => {
  tagPickerMode.value = null;
  tagPickerSearch.value = '';
  tagPickerSuggestions.value = [];
};

const onTagPickerInput = () => {
  if (tagDebounce) clearTimeout(tagDebounce);
  const q = tagPickerSearch.value.trim();
  if (!q) { tagPickerSuggestions.value = []; return; }
  tagDebounce = setTimeout(async () => {
    tagPickerSuggestions.value = await api.searchTags(q);
  }, 200);
};

const batchAddTag = async (tag: { id: number; name: string }) => {
  closeTagPicker();
  isBatchTagging.value = true;
  try {
    const ids = selectedItemsData.value.map(i => i.id);
    await Promise.all(ids.map(id => api.tagItem(id, tag.id)));
    await loadAll();
    showToast(`已為 ${ids.length} 個項目加上「${tag.name}」`, 'success');
  } catch (e: any) {
    showToast('批次加標籤失敗：' + (e?.message ?? e), 'error');
  } finally {
    isBatchTagging.value = false;
  }
};

const batchRemoveTag = async (tag: { id: number; name: string }) => {
  closeTagPicker();
  isBatchTagging.value = true;
  try {
    const ids = selectedItemsData.value.map(i => i.id);
    await Promise.all(ids.map(id => api.untagItem(id, tag.id).catch(() => {})));
    await loadAll();
    showToast(`已從 ${ids.length} 個項目移除「${tag.name}」`, 'success');
  } catch (e: any) {
    showToast('批次移標籤失敗：' + (e?.message ?? e), 'error');
  } finally {
    isBatchTagging.value = false;
  }
};

const batchDelete = async () => {
  const paths = selectedPaths.value;
  if (!paths.length) return;
  if (!await confirmDialog(`確定將選取的 ${paths.length} 個項目移至資源回收筒？`)) return;
  isBatchDeleting.value = true;
  try {
    await Promise.all(paths.map(p => api.trashItem(p, { allowMissing: !itemByPath.value.has(pathKey(p)) })));
    clearSelection();
    await loadAll();
  } catch (e: any) {
    showToast('批次刪除失敗：' + (e?.message ?? e), 'error');
  } finally {
    isBatchDeleting.value = false;
  }
};


const ARCHIVE_EXTS = ['zip', 'rar', '7z', 'cbz', 'cbr'];
const readerItem = ref<Item | null>(null);
type ScrollRestorableView = {
  restoreScrollPosition: () => void;
  captureScrollPosition: () => void;
};
const fileExplorerTableRef = ref<ScrollRestorableView | null>(null);
const thumbnailGridRef = ref<ScrollRestorableView | null>(null);

const getActiveGalleryView = (): ScrollRestorableView | null => (
  viewMode.value === 'list' ? fileExplorerTableRef.value : thumbnailGridRef.value
);

const captureGalleryScrollPosition = () => {
  getActiveGalleryView()?.captureScrollPosition();
};

const restoreGalleryScrollPosition = () => {
  const restore = () => {
    getActiveGalleryView()?.restoreScrollPosition();
  };

  restore();
  nextTick(() => {
    restore();
    requestAnimationFrame(restore);
  });
};

const handleReaderClose = () => {
  readerItem.value = null;
  restoreGalleryScrollPosition();
};

const findDbItemForFileItem = (fileItem: FileItem): Item | null => {
  const exact = itemByPath.value.get(pathKey(fileItem.path));
  if (exact) return exact;

  const expectedType = fileItem.isDir ? 'folder' : 'file';
  const normalizedName = fileItem.name.toLowerCase();
  const matches = [...itemByPath.value.values()].filter(item =>
    item.itemType === expectedType && item.name.toLowerCase() === normalizedName
  );
  return matches.length === 1 ? matches[0] : null;
};

const createReaderItemFromFile = (fileItem: FileItem): Item => ({
  id: 0,
  path: fileItem.path,
  itemType: 'file',
  name: fileItem.name,
  fileSize: fileItem.fileSize,
  fileModifiedAt: null,
  coverCachePath: null,
  fingerprint: null,
  note: null,
  category: null,
  existsOnDisk: true,
  missingSince: null,
  lastSeenAt: null,
  openCount: 0,
  importAt: '',
  tags: [],
});

const getOrImportDbItem = async (fileItem: FileItem): Promise<Item | null> => {
  const existing = findDbItemForFileItem(fileItem);
  if (existing) return existing;

  try {
    return await api.quickImportItem(fileItem.path);
  } catch (e: any) {
    showToast('匯入失敗：' + (e?.message ?? e), 'error');
    return null;
  }
};

const openReaderForFileItem = async (fileItem: FileItem): Promise<boolean> => {
  const existing = findDbItemForFileItem(fileItem);
  if (!fileItem.isDir && !isReadableArchiveItem(fileItem)) return false;

  if (!fileItem.isDir) {
    captureGalleryScrollPosition();
    readerItem.value = createReaderItemFromFile(fileItem);
    return true;
  }

  const dbItem = existing ?? await getOrImportDbItem(fileItem);
  if (!dbItem || !isReadableFileItem(fileItem, dbItem)) return false;
  captureGalleryScrollPosition();
  readerItem.value = dbItem;
  return true;
};

const recordItemOpen = async (path: string) => {
  await recordOpenForPath(path, api.recordItemOpen);
  await loadAll();
};

const openSystemFile = async (path: string) => {
  await openFileAndRecord(path, api.openFile, api.recordItemOpen);
  await loadAll();
};

const handleFileItemDblClick = async (item: FileItem) => {
  if (item.isDir) {
    emit('navigateDir', item.path);
    return;
  }

  if (await openReaderForFileItem(item)) {
    await recordItemOpen(item.path);
    return;
  }

  if (ARCHIVE_EXTS.includes(item.extension?.toLowerCase() ?? '')) {
    await openSystemFile(item.path);
  } else {
    const dbItem = itemByPath.value.get(pathKey(item.path));
    if (dbItem) openPreviewEdit(dbItem);
    else await openSystemFile(item.path);
  }
};

const { isRandomOpening, openRandomItem } = useRandomOpen({
  getItems: () => filteredFileItems.value.filter(item => (
    itemByPath.value.get(pathKey(item.path))?.existsOnDisk !== false
  )),
  openItem: async item => {
    selectPath(item.path);
    await handleFileItemDblClick(item);
  },
  showToast,
});

const handleContextDetail = async (fileItem: FileItem) => {
  await openPreviewEditForFileItem(fileItem);
};

const { itemTypes, load: loadRuleSets } = useItemTypes();
const handleEditRules = async (fileItem: FileItem) => {
  try {
    await loadRuleSets();
    const dbItem = itemByPath.value.get(pathKey(fileItem.path));
    const ruleSet = dbItem ? await resolveEffectiveItemRuleSet(dbItem, itemTypes.value) : null;
    emit('editRules', ruleSet?.name);
  } catch (error) {
    showToast('讀取標籤規則失敗：' + String(error), 'error');
  }
};

const handleContextRename = async (fileItem: FileItem, newName: string) => {
  let dbItem = itemByPath.value.get(pathKey(fileItem.path));
  if (!dbItem) {
    try {
      dbItem = await api.quickImportItem(fileItem.path);
    } catch (e: any) {
      showToast('匯入失敗：' + (e?.message ?? e), 'error');
      return;
    }
  }
  try {
    const updated = await api.renameItem(dbItem.id, newName);
    await syncTagsAfterRename(dbItem, updated);
    await handleRenamed(updated);
    emit('tagsChanged');
  } catch (e: any) {
    showToast('重新命名失敗：' + (e?.message ?? e), 'error');
  }
};

const handleReadFileItem = async (item: FileItem) => {
  if (await openReaderForFileItem(item)) {
    await recordItemOpen(item.path);
  } else {
    showToast('這個項目目前沒有可閱讀的圖片內容', 'error');
  }
};

const handleDelete = async (fileItem: FileItem) => {
  const label = fileItem.isDir ? `資料夾「${fileItem.name}」` : `檔案「${fileItem.name}」`;
  if (!await confirmDialog(`確定將 ${label} 移至資源回收筒？`)) return;
  try {
    await api.trashItem(fileItem.path, { allowMissing: !itemByPath.value.has(pathKey(fileItem.path)) });
    removeSelectedPath(fileItem.path);
    await loadAll();
  } catch (e: any) {
    showToast('刪除失敗：' + (e?.message ?? e), 'error');
  }
};

const handleRenamed = async (updated: Item) => {
  selectPath(updated.path);
  await loadAll();
  emit('itemUpdated');
};

const previewTab = ref<'info' | 'edit'>('info');
const metadataLookupItem = ref<Item | null>(null);

const handleGalleryItemClick = (item: FileItem, event: MouseEvent) => {
  previewTab.value = 'info';
  handleFileItemClick(item, event);
};

const openPreviewEdit = (item: Item) => {
  selectPath(item.path);
  previewTab.value = 'edit';
  isPreviewOpen.value = true;
};

const openPreviewEditForFileItem = async (fileItem: FileItem) => {
  const dbItem = await getOrImportDbItem(fileItem);
  if (!dbItem) return;

  if (!itemByPath.value.has(pathKey(dbItem.path))) {
    await loadAll();
  }
  openPreviewEdit(dbItem);
};

const handleMetadataLookup = async (fileItem: FileItem) => {
  const dbItem = await getOrImportDbItem(fileItem);
  if (!dbItem) return;
  metadataLookupItem.value = dbItem;
};

const handleMetadataApplied = async () => {
  if (metadataLookupItem.value) {
    try {
      metadataLookupItem.value = await api.getItem(metadataLookupItem.value.id);
    } catch (e) {
      console.error('handleMetadataApplied: failed to reload item', e);
    }
  }
  await loadAll();
  emit('tagsChanged');
  emit('itemUpdated');
  metadataLookupItem.value = null;
};

const handlePreviewUpdated = async () => {
  await loadAll();
  emit('itemUpdated');
};

const handlePreviewTagsChanged = async () => {
  emit('tagsChanged');
};


const handleSort = (col: string) => {
  if (col !== 'name' && col !== 'size' && col !== 'date') return;
  if (sortBy.value === col) {
    sortDir.value = sortDir.value === 'asc' ? 'desc' : 'asc';
  } else {
    sortBy.value = col;
    sortDir.value = col === 'name' ? 'asc' : 'desc';
  }
};

const sortColLabels: Record<string, string> = { name: '名稱', size: '大小', date: '日期' };
const sortBtnLabel = computed(() =>
  `${sortColLabels[sortBy.value]} ${sortDir.value === 'asc' ? '↑' : '↓'}`
);

const totalCount = computed(() =>
  props.selectedTagId != null ? itemsData.value.length : fileItems.value.length
);

const totalSizeBytes = computed(() => {
  const list = props.selectedTagId != null ? itemsData.value : fileItems.value;
  return list.reduce((s, i) => s + (i.fileSize ?? 0), 0);
});

const totalSizeLabel = computed(() => formatSize(totalSizeBytes.value) || '—');

const filterLabel = computed(() => {
  if (props.selectedTagId != null) return '標籤篩選';
  if (gallerySearch.value.trim()) return `"${gallerySearch.value.trim()}"`;
  return '全部';
});

const emptyStateTitle = computed(() =>
  frequentMode.value ? '還沒有常用項目' : '此目錄沒有任何檔案'
);

const workspaceTitle = computed(() => {
  if (props.sourcePath) {
    return props.sourcePath.replace(/[/\\]+$/, '').split(/[/\\]/).filter(Boolean).pop() ?? '工作目錄';
  }
  if (props.selectedTagId != null) {
    return props.allTags.find(tag => tag.id === props.selectedTagId)?.name ?? '標籤結果';
  }
  return '典藏工作台';
});

const workspaceBreadcrumb = computed(() => {
  if (props.sourcePath) {
    const parts = props.sourcePath.replace(/\\/g, '/').split('/').filter(Boolean).slice(0, -1);
    return parts.length > 2 ? `… / ${parts.slice(-2).join(' / ')}` : parts.join(' / ');
  }
  return props.selectedTagId != null ? '跨工作目錄 / 標籤結果' : '';
});

const emptyStateHint = computed(() => (
  frequentMode.value ? '開啟內容後，常用項目會依使用次數排列在這裡。' : '這個位置目前沒有可顯示的內容。'
));


const {
  isPreviewOpen,
  isResizing,
  previewWidth,
  startResizing,
  stopResizing,
} = useGalleryPreviewResize();

const { openDetails } = useGalleryDetails({
  itemByPath,
  previewTab,
  isPreviewOpen,
  selectItem: handleFileItemClick,
  importItem: api.quickImportItem,
  reloadItems: loadAll,
  onError: error => showToast('無法載入詳情：' + String(error), 'error'),
});

// loadAll 後 selectedItem 由 computed 自動更新，不需要任何額外操作
const refresh = () => loadAll();

watch(() => props.sourcePath, () => {
  clearSelection();
  loadAll();
});

watch(() => props.selectedTagId, () => {
  loadAll();
});

watch([gallerySearch, sortBy, sortDir, frequentMode], () => {
  // Filesystem mode derives these filters from the real directory listing.
  // Tag mode must reload because filtering, ordering, and pagination happen
  // over the complete database result on the backend.
  if (props.selectedTagId != null) loadAll();
});

onMounted(() => {
  loadAll();
  document.addEventListener('click', onDocClick);
});

onUnmounted(() => {
  stopResizing();
  document.removeEventListener('click', onDocClick);
});

const onDocClick = (e: MouseEvent) => {
  if (tagPickerMode.value && !(e.target as HTMLElement).closest('.batch-tag-wrap')) {
    closeTagPicker();
  }
};

defineExpose({ refresh });


const parentPath = computed(() => {
  if (!props.sourcePath) return null;
  const p = props.sourcePath.replace(/[/\\]+$/, '');
  const lastSep = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\'));
  return lastSep > 0 ? p.slice(0, lastSep) : null;
});

const goUp = () => { if (parentPath.value) emit('navigateDir', parentPath.value); };
</script>

<template>
  <div class="main-layout">
    <div class="gallery-container">
      <div class="header">
        <div class="workspace-heading">
          <div class="workspace-title-block">
            <p v-if="workspaceBreadcrumb" class="workspace-breadcrumb" :title="sourcePath ?? ''">{{ workspaceBreadcrumb }}</p>
            <h1>{{ workspaceTitle }}</h1>
          </div>
        </div>

        <GalleryToolbar
          :sourcePath="sourcePath"
          v-model:searchQuery="gallerySearch"
          :sortBy="sortBy"
          :sortDir="sortDir"
          :sortLabel="sortBtnLabel"
          v-model:viewMode="viewMode"
          v-model:frequentMode="frequentMode"
          :isLoading="isLoading"
          :hasParent="!!parentPath"
          @refresh="loadAll"
          @goUp="goUp"
          @updateSortBy="handleSort"
          @toggleSortDir="handleSort(sortBy)"
        />

        <GalleryInfoBar
          v-if="sourcePath || selectedTagId != null"
          :count="filteredFileItems.length"
          :totalCount="totalCount"
          :searchQuery="gallerySearch"
          :filterLabel="filterLabel"
          :sizeLabel="totalSizeLabel"
        />

        <div v-if="selectedPaths.length > 1" class="selection-command-bar">
          <span class="batch-count">已選取 {{ selectedPaths.length }} 項</span>
          <button class="batch-btn" @click="clearMultiSelect">取消選取</button>

          <div class="batch-tag-wrap">
            <button class="batch-btn" :disabled="isBatchTagging" @click="tagPickerMode === 'add' ? closeTagPicker() : openTagPicker('add')">
              ＋ 加標籤
            </button>
            <div v-if="tagPickerMode === 'add'" class="tag-picker-popover surface-popover">
              <input
                v-model="tagPickerSearch"
                class="tag-picker-input"
                placeholder="搜尋標籤…"
                @input="onTagPickerInput"
                autofocus
              />
              <div class="tag-picker-list">
                <div
                  v-for="t in tagPickerSuggestions"
                  :key="t.id"
                  class="tag-picker-item"
                  @mousedown.prevent="batchAddTag(t)"
                >{{ t.name }}</div>
                <div v-if="tagPickerSearch && !tagPickerSuggestions.length" class="tag-picker-empty">無符合標籤</div>
              </div>
            </div>
          </div>

          <div class="batch-tag-wrap">
            <button class="batch-btn" :disabled="isBatchTagging || !removableTags.length" @click="tagPickerMode === 'remove' ? closeTagPicker() : openTagPicker('remove')">
              － 移標籤
            </button>
            <div v-if="tagPickerMode === 'remove'" class="tag-picker-popover surface-popover">
              <div class="tag-picker-list">
                <div
                  v-for="t in removableTags"
                  :key="t.id"
                  class="tag-picker-item"
                  @mousedown.prevent="batchRemoveTag(t)"
                >{{ t.name }}</div>
                <div v-if="!removableTags.length" class="tag-picker-empty">已選項目無標籤</div>
              </div>
            </div>
          </div>

          <button class="batch-btn batch-danger" :disabled="isBatchDeleting" @click="batchDelete">
            {{ isBatchDeleting ? '刪除中...' : '移至資源回收筒' }}
          </button>
        </div>

        <div v-if="externalChangesReady && externalChanges.length" class="external-change-banner">
          <span class="external-change-text">
            偵測到 <strong>{{ externalChanges.length }}</strong> 筆外部更動
          </span>
          <button class="external-change-open" @click="emit('openFileHealth')">開啟檔案健檢</button>
        </div>
      </div>

      <div class="table-wrapper">
        <div v-if="!sourcePath && selectedTagId == null" class="no-workspace-state">
          <span class="state-index"><AppIcon name="archive" :size="28" /></span>
          <span class="state-kicker">No collection selected</span>
          <h3>先選擇一個典藏位置</h3>
          <p>從左側選擇工作目錄或標籤，內容會顯示在這裡。</p>
        </div>

        <div v-else-if="isLoading" class="loader">
          <div class="spinner"></div>
          <span class="state-kicker">Reading index</span>
          <h3>正在讀取內容</h3>
        </div>

        <div v-else-if="loadError" class="error-state">
          <span class="state-kicker">Read error</span>
          <h3>無法讀取這個目錄</h3>
          <p>{{ loadError }}</p>
          <button class="page-btn" @click="loadAll">重試</button>
        </div>

        <div v-else-if="filteredFileItems.length === 0" class="empty-state">
          <span class="state-kicker">Empty index</span>
          <h3>{{ emptyStateTitle }}</h3>
          <p>{{ emptyStateHint }}</p>
        </div>

        <FileExplorerTable
          v-else-if="viewMode === 'list'"
          ref="fileExplorerTableRef"
          :key="'list-' + props.sourcePath + '-' + String(props.selectedTagId ?? '')"
          :items="filteredFileItems"
          :itemByPath="itemByPath"
          :selectedItemPath="selectedFileItemPath"
          :selectedPaths="selectedPaths"
          :searchQuery="gallerySearch"
          :sortBy="sortBy"
          :sortDir="sortDir"
          :scrollStateKey="scrollContextKey"
          :initialScrollTop="initialScrollTop"
          :isRandomOpening="isRandomOpening"
          @click="handleGalleryItemClick"
          @dblclick="handleFileItemDblClick"
          @randomOpen="openRandomItem"
          @read="handleReadFileItem"
          @showDetails="openDetails"
          @detail="handleContextDetail"
          @metadataLookup="handleMetadataLookup"
          @editRules="handleEditRules"
          @rulesApplied="loadAll"
          @rename="handleContextRename"
          @delete="handleDelete"
          @sort="handleSort"
          @scrollPositionChange="handleScrollPositionChange"
        />
        <ThumbnailGridView
          v-else
          ref="thumbnailGridRef"
          :items="filteredFileItems"
          :itemByPath="itemByPath"
          :selectedItemPath="selectedFileItemPath"
          :selectedPaths="selectedPaths"
          :searchQuery="gallerySearch"
          :scrollStateKey="scrollContextKey"
          :initialScrollTop="initialScrollTop"
          :showOpenCount="frequentMode"
          :isRandomOpening="isRandomOpening"
          @click="handleGalleryItemClick"
          @dblclick="handleFileItemDblClick"
          @randomOpen="openRandomItem"
          @read="handleReadFileItem"
          @showDetails="openDetails"
          @detail="handleContextDetail"
          @metadataLookup="handleMetadataLookup"
          @editRules="handleEditRules"
          @rulesApplied="loadAll"
          @rename="handleContextRename"
          @delete="handleDelete"
          @scrollPositionChange="handleScrollPositionChange"
        />
      </div>

      <div class="status-bar" v-if="selectedTagId != null && tagTotalPages > 1">
        <div class="pagination">
          <button class="page-btn" :disabled="tagPage === 0" @click="gotoTagPage(tagPage - 1)">‹</button>
          <span class="page-info">{{ tagPage + 1 }} / {{ tagTotalPages }}</span>
          <button class="page-btn" :disabled="tagPage >= tagTotalPages - 1" @click="gotoTagPage(tagPage + 1)">›</button>
        </div>
      </div>
    </div>

    <div
      v-if="isPreviewOpen"
      class="inspector-resizer"
      :class="{ 'is-resizing': isResizing }"
      @mousedown="startResizing"
    ></div>

    <PreviewPane
      v-if="isPreviewOpen"
      :item="selectedItem"
      :allTags="allTags"
      :initialTab="previewTab"
      :style="{ width: previewWidth + 'px', minWidth: previewWidth + 'px' }"
      @tag-click="emit('jumpToTag', $event.id)"
      @updated="handlePreviewUpdated"
      @tagsChanged="handlePreviewTagsChanged"
      @deleted="emit('itemDeleted')"
      @close="isPreviewOpen = false"
    />

    <ComicSlideReader
      :item="readerItem"
      @close="handleReaderClose"
    />

    <MetadataLookupModal
      :visible="metadataLookupItem !== null"
      :item="metadataLookupItem"
      @close="metadataLookupItem = null"
      @applied="handleMetadataApplied"
    />
  </div>
</template>

<style scoped>
.main-layout {
  display: flex;
  flex: 1;
  overflow: hidden;
  height: 100vh;
}

.gallery-container {
  flex: 1;
  min-width: 0;
  padding: 14px 22px 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.inspector-resizer {
  width: 4px;
  height: 100vh;
  cursor: col-resize;
  background: transparent;
  transition: background 0.2s, width 0.2s;
  z-index: 100;
  position: relative;
}

.inspector-resizer:hover, .inspector-resizer.is-resizing {
  background: var(--accent);
  width: 6px;
  box-shadow: 0 0 10px var(--accent);
}

.header { margin-bottom: 12px; }

.workspace-heading {
  min-width: 0;
  padding: 2px 2px 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.workspace-title-block {
  min-width: 0;
}

.state-kicker {
  color: var(--content-muted);
  font-family: var(--font-mono);
  font-size: 9px;
  font-weight: 500;
  letter-spacing: 0.16em;
  text-transform: uppercase;
}

.workspace-title-block h1 {
  margin: 3px 0 2px;
  color: var(--content-primary);
  font-family: var(--font-sans);
  font-size: 21px;
  font-weight: 650;
  letter-spacing: -0.02em;
  line-height: 1.1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.workspace-breadcrumb {
  margin: 0;
  color: var(--content-muted);
  font-family: var(--font-jp);
  font-size: 0.72rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}


.external-change-banner {
  margin-top: 8px;
  padding: 8px 12px;
  border: 1px solid var(--color-warning, #c58b2a);
  border-radius: var(--radius-md);
  background: var(--color-warning-bg-subtle, rgba(197, 139, 42, 0.12));
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.external-change-text {
  flex: 1;
  min-width: 0;
  color: var(--text-primary);
  font-size: 0.82rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.external-change-open {
  border: 1px solid var(--color-warning, #c58b2a);
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
  color: var(--text-primary);
  padding: 5px 12px;
  cursor: pointer;
  font-size: 0.78rem;
  white-space: nowrap;
  flex-shrink: 0;
  transition: background 0.15s;
}
.external-change-open:hover { background: var(--bg-overlay-soft); }

.table-wrapper {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.no-workspace-state, .loader, .empty-state, .error-state {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  color: var(--content-muted);
  text-align: center;
}

.state-index {
  width: 54px;
  height: 54px;
  margin-bottom: 7px;
  display: grid;
  place-items: center;
  color: var(--accent);
  background: var(--accent-bg-subtle);
  border: 1px solid var(--accent-border);
  border-radius: var(--radius-lg);
}

.no-workspace-state h3,
.loader h3,
.empty-state h3,
.error-state h3 {
  color: var(--content-primary);
  font-size: 1rem;
  font-weight: 600;
}

.no-workspace-state p,
.empty-state p,
.error-state p {
  max-width: 360px;
  color: var(--content-muted);
  font-family: var(--font-jp);
  font-size: 0.76rem;
}
.spinner {
  width: 30px;
  height: 30px;
  border: 3px solid var(--border-default);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
  margin-bottom: 10px;
}

@keyframes spin { to { transform: rotate(360deg); } }

.status-bar {
  padding: 6px 4px 0;
  font-size: 0.78rem;
  color: var(--text-secondary);
  display: flex;
  align-items: center;
  gap: 12px;
}

.pagination {
  display: flex;
  align-items: center;
  gap: 6px;
}

.page-btn {
  background: transparent;
  border: 1px solid var(--border-default);
  color: var(--text-secondary);
  font-size: 0.9rem;
  cursor: pointer;
  padding: 1px 7px;
  border-radius: 4px;
  line-height: 1.4;
}
.page-btn:disabled { opacity: 0.3; cursor: default; }
.page-btn:hover:not(:disabled) { background: var(--bg-overlay-soft); color: var(--text-primary); }

.page-info { font-family: var(--font-mono); font-size: 0.75rem; }

.selection-command-bar {
  position: relative;
  min-height: 42px;
  margin-top: 8px;
  padding: 7px 8px 7px 11px;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 7px;
  background: var(--surface-raised);
  border: 1px solid var(--line-default);
  border-left: 2px solid var(--catalog-spine);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-sm);
  z-index: 150;
  animation: selection-in var(--transition-base) ease-out;
}

@keyframes selection-in { from { transform: translateY(-5px); opacity: 0; } }

.batch-count { font-weight: 600; color: var(--accent); font-size: 0.9rem; margin-right: 8px; }
.batch-btn {
  background: var(--bg-overlay-soft);
  border: 1px solid var(--border-default);
  color: var(--text-primary);
  padding: 5px 14px;
  border-radius: var(--radius-sm);
  cursor: pointer;
  font-size: 0.85rem;
  transition: all 0.2s;
}
.batch-btn:disabled { opacity: 0.5; cursor: not-allowed; }
.batch-btn:hover:not(:disabled) { background: var(--bg-overlay-strong); border-color: var(--text-secondary); }
.batch-danger { color: var(--color-danger); }
.batch-danger:hover:not(:disabled) { background: var(--color-danger-bg-subtle); border-color: var(--color-danger); }

.batch-tag-wrap { position: relative; }
.tag-picker-popover {
  position: absolute;
  top: calc(100% + 8px);
  left: 50%;
  transform: translateX(-50%);
  background: var(--bg-elevated);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-md);
  width: 220px;
  box-shadow: var(--shadow-popover);
  padding: 8px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.tag-picker-input {
  background: var(--bg-panel);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  color: var(--text-primary);
  padding: 6px 10px;
  font-size: 0.85rem;
  outline: none;
}
.tag-picker-input:focus { border-color: var(--accent); }
.tag-picker-list { max-height: 200px; overflow-y: auto; display: flex; flex-direction: column; gap: 2px; }
.tag-picker-item {
  padding: 6px 10px;
  border-radius: 4px;
  cursor: pointer;
  font-size: 0.85rem;
  color: var(--text-secondary);
}
.tag-picker-item:hover { background: var(--bg-overlay-soft); color: var(--text-primary); }
.tag-picker-empty { padding: 10px; text-align: center; font-size: 0.8rem; color: var(--text-tertiary); }

@media (max-width: 959px) {
  .gallery-container {
    padding-inline: 12px;
  }

  .inspector-resizer {
    display: none;
  }
}
</style>
