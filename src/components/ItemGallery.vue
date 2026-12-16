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
import GalleryOptions from './GalleryOptions.vue';
import QuickTagPane from './QuickTagPane.vue';
import { useTagShortcuts } from '../composables/useTagShortcuts';
import { emptyFilter, filterIds, filterKey, toggleFilterTag, type GalleryFilter, type TagFilter } from '../utils/galleryFilters';
import { useToast } from '../composables/useToast';
import { useRenameTagSync } from '../composables/useRenameTagSync';
import type { SourceStatus } from '../composables/useSources';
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
  active: boolean;
  sourcePath: string | null;
  sourceStatus?: SourceStatus;
  returningFolder?: string | null;
  tagFilter?: TagFilter;
  viewStateKey?: string;
  allTags: Tag[];
}>();

const emit = defineEmits<{
  (e: 'update:tagFilter', filter: TagFilter): void;
  (e: 'addSource'): void;
  (e: 'retrySources'): void;
  (e: 'openTags'): void;
  (e: 'navigateDir', path: string, random?: boolean): void;
  (e: 'jumpToTag', tagId: number): void;
  (e: 'openFileHealth'): void;
  (e: 'itemUpdated'): void;
  (e: 'itemDeleted'): void;
  (e: 'tagsChanged'): void;
  (e: 'editRules', ruleName?: string): void;
}>();

const { show: showToast, confirm: confirmDialog } = useToast();
const { syncTagsAfterRename } = useRenameTagSync();

const { sortBy, sortDir, viewMode, frequentMode, gallerySearch, density, coverSize, getScrollTop, setScrollTop } = useGalleryViewState(
  props.viewStateKey ?? 'default'
);

// Gallery logic composable
const {
  fileItems,
  isLoading,
  loadError,
  externalChanges,
  externalChangesReady,
  tagPage,
  tagTotalPages,
  tagTotalCount,
  itemByPath,
  filteredFileItems,
  loadAll,
  refresh,
  gotoTagPage,
} = useGalleryData(
  () => props.sourcePath,
  () => props.tagFilter ?? null,
  () => gallerySearch.value,
  () => sortBy.value,
  () => sortDir.value,
  () => frequentMode.value
);

const tagFilterKey = computed(() => props.tagFilter ? filterKey(props.tagFilter) : null);
const scrollContextKey = computed(() => buildGalleryScrollContextKey({
  viewMode: viewMode.value,
  sourcePath: props.sourcePath,
  tagFilterKey: tagFilterKey.value,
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
  hiddenCount,
  visibleSelection,
  keepVisible,
  clearSelection,
  removeSelectedPath,
  selectPath,
} = useGallerySelection(filteredFileItems, itemByPath);

const quickOpen = ref(false);
const isBatchTagging = ref(false);
const { rememberTag } = useTagShortcuts();
const busy = computed(() => isBatchTagging.value || isBatchDeleting.value || isLoading.value);
const canBatch = computed(() => selectedPaths.value.length > 0 && !busy.value && !loadError.value && !hiddenCount.value);

const changeTag = async (input: Tag | string, add: boolean) => {
  if (!canBatch.value || !externalChangesReady.value) return;
  const paths = [...selectedPaths.value];
  const ids = selectedItemsData.value.map(item => item.id);
  const missing = add ? paths.filter(path => !itemByPath.value.has(pathKey(path))) : [];
  isBatchTagging.value = true;
  try {
    // Untracked filesystem entries have no database ID until explicitly tagged.
    for (let i = 0; i < missing.length; i += 6) {
      const imported = await Promise.all(missing.slice(i, i + 6).map(path => api.quickImportItem(path)));
      ids.push(...imported.map(item => item.id));
    }
    const tag = typeof input === 'string' ? await api.createTag(input) : input;
    const changed = await api.setItemsTag(ids, tag.id, add);
    if (add) rememberTag(tag.id);
    showToast('已為 ' + changed + ' 個項目' + (add ? '加上' : '移除') + '「' + tag.name + '」', 'success');
  } catch (error) {
    showToast('更新標籤失敗：' + String(error), 'error');
  } finally {
    emit('tagsChanged');
    emit('itemUpdated');
    isBatchTagging.value = false;
  }
};

const batchDelete = async () => {
  if (!canBatch.value) return;
  const paths = [...selectedPaths.value];
  const preview = paths.slice(0, 3).map(path => path.split(/[\\/]/).pop()).join('、');
  if (!await confirmDialog('確定將選取的 ' + paths.length + ' 個項目移至資源回收筒？\n' + preview + (paths.length > 3 ? '…' : ''))) return;
  if (!canBatch.value || paths.length !== selectedPaths.value.length ||
      paths.some((path, i) => path !== selectedPaths.value[i])) return;
  isBatchDeleting.value = true;
  try {
    const attempts = await Promise.allSettled(paths.map(path =>
      api.trashItem(path, { allowMissing: !itemByPath.value.has(pathKey(path)) })
    ));
    const failed = attempts.filter(result => result.status === 'rejected');
    if (failed.length) showToast(failed.length + ' 個項目移除失敗：' + String(failed[0].reason), 'error');
    clearSelection();
    emit('itemDeleted');
    emit('tagsChanged');
  } finally {
    isBatchDeleting.value = false;
  }
};

const ARCHIVE_EXTS = ['zip', 'rar', '7z', 'cbz', 'cbr'];
const readerItem = ref<Item | null>(null);
const pendingReveal = ref<string | null>(null);
type ScrollRestorableView = {
  restoreScrollPosition: (index?: number) => void;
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
  if (!pendingReveal.value) restoreGalleryScrollPosition();
};

const revealSelection = async (path: string, afterMount = false) => {
  await nextTick();
  // On a return the virtual views restore their saved offset during mount.
  // Let them measure the viewport first, then give the exact pick priority.
  if (afterMount) await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
  if (!props.active || selectedFileItemPath.value !== path || readerItem.value) return;
  const index = filteredFileItems.value.findIndex(item => item.path === path);
  if (index >= 0) getActiveGalleryView()?.restoreScrollPosition(index);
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

const refreshAfterOpen = (path: string) => {
  // In a paged frequent view the increased count can move the pick to an earlier page.
  if (pendingReveal.value === path && selectedFileItemPath.value === path &&
      props.tagFilter && frequentMode.value && tagPage.value > 0) {
    return gotoTagPage(tagPage.value, itemByPath.value.get(pathKey(path))?.id);
  }
  return refresh();
};

const recordItemOpen = async (path: string) => {
  await recordOpenForPath(path, api.recordItemOpen);
  await refreshAfterOpen(path);
};

const openSystemFile = async (path: string) => {
  await openFileAndRecord(path, api.openFile, api.recordItemOpen);
  await refreshAfterOpen(path);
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
    pendingReveal.value = item.path;
    if (item.isDir) {
      emit('navigateDir', item.path, true);
      return;
    }
    // Capture the pick rather than the old viewport if the reader closes before
    // the open count has been saved. Recheck the final order after the refresh.
    await revealSelection(item.path);
    await handleFileItemDblClick(item);
  },
  showToast,
});

watch([pendingReveal, readerItem, isRandomOpening, isLoading, externalChangesReady, () => props.active],
  ([target, reader, opening, loading, ready, active]) => {
    if (!target || reader || opening || loading || !ready || !active) return;
    pendingReveal.value = null;
    if (target === props.returningFolder && !selectedPaths.value.length) {
      const key = pathKey(target);
      const folder = filteredFileItems.value.find(item => item.isDir && pathKey(item.path) === key);
      if (folder) selectPath(folder.path);
    }
    const selected = selectedFileItemPath.value;
    if (selected && pathKey(selected) === pathKey(target)) void revealSelection(selected, true);
  }, { flush: 'post' });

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
    selectPath(updated.path);
    emit('itemUpdated');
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
    emit('itemDeleted');
    emit('tagsChanged');
  } catch (e: any) {
    showToast('刪除失敗：' + (e?.message ?? e), 'error');
  }
};

const previewTab = ref<'info' | 'edit'>('info');
const metadataLookupItem = ref<Item | null>(null);

const handleGalleryItemClick = (item: FileItem, event: MouseEvent) => {
  previewTab.value = 'info';
  handleFileItemClick(item, event);
};

const openPreviewEdit = (item: Item) => {
  quickOpen.value = false;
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

const handleMetadataApplied = () => {
  emit('tagsChanged');
  emit('itemUpdated');
  metadataLookupItem.value = null;
};

const handleSort = (col: string) => {
  if (col !== 'name' && col !== 'size' && col !== 'date') return;
  frequentMode.value = false;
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

const currentFilter = computed<GalleryFilter>(() => ({
  tags: props.tagFilter ?? emptyFilter(),
  search: gallerySearch.value.trim(),
  frequent: frequentMode.value,
}));
const activeTagIds = computed(() => filterIds(currentFilter.value.tags));
const isSingleRequiredTag = computed(() => props.tagFilter?.all.length === 1 && activeTagIds.value.length === 1);
const hasCollection = computed(() => !!props.sourcePath || !!props.tagFilter);
const totalCount = computed(() => props.tagFilter ? tagTotalCount.value : fileItems.value.length);
const totalSizeLabel = computed(() => {
  const total = filteredFileItems.value.reduce((s, item) => s + (item.fileSize ?? 0), 0);
  return total ? formatSize(total) : '';
});
const clearSearch = () => {
  gallerySearch.value = '';
  frequentMode.value = false;
};
const applyFilter = (filter: GalleryFilter) => {
  gallerySearch.value = filter.search;
  frequentMode.value = filter.frequent;
  if (props.tagFilter) emit('update:tagFilter', filter.tags);
};
const clearFilters = () => applyFilter({ search: '', frequent: false, tags: emptyFilter() });

const workspaceTitle = computed(() => {
  if (props.sourcePath) {
    return props.sourcePath.replace(/[/\\]+$/, '').split(/[/\\]/).filter(Boolean).pop() ?? '工作目錄';
  }
  if (props.tagFilter) {
    if (isSingleRequiredTag.value) {
      return props.allTags.find(tag => tag.id === props.tagFilter?.all[0])?.name ?? '標籤結果';
    }
    return activeTagIds.value.length ? '標籤結果' : '全部項目';
  }
  return '典藏工作台';
});

const workspaceBreadcrumb = computed(() => {
  if (props.sourcePath) {
    const parts = props.sourcePath.replace(/\\/g, '/').split('/').filter(Boolean).slice(0, -1);
    return parts.length > 2 ? `… / ${parts.slice(-2).join(' / ')}` : parts.join(' / ');
  }
  return props.tagFilter ? '跨工作目錄' : '';
});

const emptyState = computed(() => {
  const term = currentFilter.value.search;
  if (term) return { title: '找不到符合「' + term + '」的項目', hint: '試試其他關鍵字，或清除目前的篩選條件。', label: '清除篩選', action: clearFilters };
  if (frequentMode.value) return { title: '沒有符合條件的常用項目', hint: '開啟過的內容會依使用次數排列。', label: '關閉常用', action: clearSearch };
  if (props.tagFilter) {
    return {
      title: isSingleRequiredTag.value ? '這個標籤尚未套用到任何可顯示的項目' : activeTagIds.value.length ? '沒有符合這組標籤的項目' : '還沒有已追蹤的項目',
      hint: activeTagIds.value.length ? '可以移除部分條件，或重新選擇標籤。' : '新增工作目錄後，就可以跨目錄整理標籤。',
      label: activeTagIds.value.length ? '返回標籤列表' : '新增目錄',
      action: () => { if (activeTagIds.value.length) { clearFilters(); emit('openTags'); } else emit('addSource'); },
    };
  }
  return { title: '此資料夾目前沒有檔案', hint: '可以回到上一層，或選擇其他工作目錄。', label: parentPath.value ? '返回上一層' : '新增目錄', action: () => parentPath.value ? goUp() : emit('addSource') };
});

const {
  isPreviewOpen,
  isResizing,
  previewWidth,
  startResizing,
  stopResizing,
} = useGalleryPreviewResize();

const { openDetails: showDetails } = useGalleryDetails({
  itemByPath,
  previewTab,
  isPreviewOpen,
  selectItem: handleFileItemClick,
  importItem: api.quickImportItem,
  reloadItems: refresh,
  onError: error => showToast('無法載入詳情：' + String(error), 'error'),
});

const openDetails = (item: FileItem) => {
  quickOpen.value = false;
  return showDetails(item);
};
const showQuickTags = computed(() => (quickOpen.value || (isPreviewOpen.value && selectedPaths.value.length > 1))
  && !!selectedPaths.value.length && !hiddenCount.value && !loadError.value);
const showInspector = computed(() => showQuickTags.value || (isPreviewOpen.value && !hiddenCount.value));
const closeInspector = () => {
  quickOpen.value = false;
  isPreviewOpen.value = false;
};
const changePage = (page: number) => {
  if (busy.value || loadError.value || page < 0 || page >= tagTotalPages.value) return;
  clearSelection();
  return gotoTagPage(page);
};
watch(() => selectedPaths.value.length, count => {
  if (!count) quickOpen.value = false;
});
watch([() => props.sourcePath, tagFilterKey, gallerySearch, sortBy, sortDir, frequentMode],
  ([path, filter], [oldPath, oldFilter]) => {
    if (path !== oldPath || filter !== oldFilter) {
      clearSelection();
      pendingReveal.value = path !== oldPath ? props.returningFolder ?? null : null;
    }
    if (path !== oldPath || filter !== null) loadAll();
  });

onMounted(loadAll);
onUnmounted(stopResizing);
defineExpose({ refresh, clearSearch });

const parentPath = computed(() => {
  if (!props.sourcePath) return null;
  const p = props.sourcePath.replace(/[/\\]+$/, '');
  const lastSep = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\'));
  if (lastSep === 2 && /^[a-z]:/i.test(p)) return p.slice(0, 3);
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
          <GalleryOptions v-if="hasCollection" :scope="viewStateKey ?? 'default'" :current="currentFilter"
            :tags="allTags" :grid="viewMode === 'grid'" v-model:density="density" v-model:coverSize="coverSize" @apply="applyFilter" />
        </div>

        <GalleryToolbar
          v-if="hasCollection"
          :canRandomOpen="!!filteredFileItems.length && !busy && !loadError && !isRandomOpening"
          @randomOpen="openRandomItem"
          :sourcePath="sourcePath"
          v-model:searchQuery="gallerySearch"
          :sortBy="sortBy"
          :sortDir="sortDir"
          :sortLabel="sortBtnLabel"
          v-model:viewMode="viewMode"
          v-model:frequentMode="frequentMode"
          :isLoading="isLoading"
          :hasParent="!!parentPath"
          @refresh="refresh"
          @goUp="goUp"
          @updateSortBy="handleSort"
          @toggleSortDir="handleSort(sortBy)"
        />

        <GalleryInfoBar
          v-if="hasCollection && !loadError"
          :loading="isLoading"
          :count="filteredFileItems.length"
          :totalCount="totalCount"
          :paged="!!tagFilter && tagTotalPages > 1"
          :current="currentFilter"
          :tags="allTags"
          :sizeLabel="totalSizeLabel"
          @clear="clearFilters"
          @remove="(group, id) => emit('update:tagFilter', toggleFilterTag(currentFilter.tags, group, id))"
        >
          <button v-if="selectedPaths.length === 1 && !hiddenCount" class="quick-link"
            :disabled="busy" @click="quickOpen = true">
            <AppIcon name="tag" :size="14" />快速貼標
          </button>
        </GalleryInfoBar>

        <div v-if="!isLoading && !loadError && (selectedPaths.length > 1 || hiddenCount)"
          class="selection-command-bar" :class="{ warning: hiddenCount > 0 }">
          <span class="batch-count" aria-live="polite">
            已選取 {{ selectedPaths.length }} 項<template v-if="hiddenCount">，其中 {{ hiddenCount }} 項未顯示</template>
          </span>
          <template v-if="hiddenCount">
            <button v-if="gallerySearch.trim() || frequentMode" class="batch-btn" @click="clearSearch">顯示全部</button>
            <button class="batch-btn primary" @click="keepVisible">
              {{ visibleSelection.length ? '只保留可見的 ' + visibleSelection.length + ' 項' : '取消全部選取' }}
            </button>
          </template>
          <template v-else>
            <button class="batch-btn" @click="clearSelection">取消選取</button>
            <button class="batch-btn" :disabled="busy" @click="quickOpen = true">快速貼標</button>
            <button class="batch-btn batch-danger" :disabled="!canBatch" @click="batchDelete">
              {{ isBatchDeleting ? '移除中…' : '移至資源回收筒' }}
            </button>
          </template>
        </div>

        <div v-if="externalChangesReady && externalChanges.length" class="external-change-banner">
          <span class="external-change-text">
            偵測到 <strong>{{ externalChanges.length }}</strong> 筆外部更動
          </span>
          <button class="external-change-open" @click="emit('openFileHealth')">開啟檔案健檢</button>
        </div>
      </div>

      <div class="table-wrapper">
        <div v-if="!hasCollection && sourceStatus === 'loading'" class="loader" role="status">
          <h3>正在讀取工作目錄</h3>
        </div>
        <div v-else-if="!hasCollection && sourceStatus === 'error'" class="error-state">
          <h3>無法讀取工作目錄</h3>
          <button class="page-btn" @click="emit('retrySources')">重試</button>
        </div>
        <div v-else-if="!hasCollection" class="no-workspace-state">
          <span class="state-index"><AppIcon name="archive" :size="28" /></span>
          <h3>開始建立你的檔案庫</h3>
          <p>選擇一個工作目錄，瀏覽檔案並加上標籤。</p>
          <button class="btn-primary state-action" @click="emit('addSource')">＋ 新增目錄</button>
        </div>

        <div v-else-if="isLoading" class="loader">
          <div class="spinner"></div>
          <h3>正在讀取內容</h3>
        </div>

        <div v-else-if="loadError" class="error-state">
          <h3>無法讀取內容</h3>
          <p>{{ loadError }}</p>
          <button class="page-btn" @click="refresh">重試</button>
        </div>

        <div v-else-if="filteredFileItems.length === 0" class="empty-state">
          <h3>{{ emptyState.title }}</h3>
          <p>{{ emptyState.hint }}</p>
          <button class="btn-primary state-action" @click="emptyState.action()">{{ emptyState.label }}</button>
        </div>

        <FileExplorerTable
          v-else-if="viewMode === 'list'"
          ref="fileExplorerTableRef"
          :key="'list-' + props.sourcePath + '-' + tagFilterKey"
          :frequentMode="frequentMode"
          @deleteSelection="batchDelete"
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
          @rulesApplied="emit('itemUpdated'); emit('tagsChanged')"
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
          @deleteSelection="batchDelete"
          :showOpenCount="frequentMode"
          :density="density"
          :coverSize="coverSize"
          :isRandomOpening="isRandomOpening"
          @click="handleGalleryItemClick"
          @dblclick="handleFileItemDblClick"
          @randomOpen="openRandomItem"
          @read="handleReadFileItem"
          @showDetails="openDetails"
          @detail="handleContextDetail"
          @metadataLookup="handleMetadataLookup"
          @editRules="handleEditRules"
          @rulesApplied="emit('itemUpdated'); emit('tagsChanged')"
          @rename="handleContextRename"
          @delete="handleDelete"
          @scrollPositionChange="handleScrollPositionChange"
        />
      </div>

      <div class="status-bar" v-if="tagFilter && !isLoading && !loadError && tagTotalPages > 1">
        <div class="pagination">
          <button class="page-btn" :disabled="busy || tagPage === 0" @click="changePage(tagPage - 1)" aria-label="上一頁">‹</button>
          <span class="page-info">{{ tagPage + 1 }} / {{ tagTotalPages }}</span>
          <button class="page-btn" :disabled="busy || tagPage >= tagTotalPages - 1" @click="changePage(tagPage + 1)" aria-label="下一頁">›</button>
        </div>
      </div>
    </div>

    <div
      v-if="showInspector"
      class="inspector-resizer"
      :class="{ 'is-resizing': isResizing }"
      @mousedown="startResizing"
    ></div>

    <div v-if="showInspector" class="inspector-slot" :style="{ '--preview-width': previewWidth + 'px' }">
      <QuickTagPane v-if="showQuickTags" :tags="allTags" :total="selectedPaths.length" :items="selectedItemsData"
        :busy="busy || !externalChangesReady" @change="changeTag" @close="closeInspector" />
      <PreviewPane
        v-else
        :item="selectedItem"
        :allTags="allTags"
        :initialTab="previewTab"
        @quickTags="quickOpen = true"
        @tag-click="emit('jumpToTag', $event.id)"
        @updated="emit('itemUpdated')"
        @tagsChanged="emit('tagsChanged')"
        @deleted="emit('itemDeleted')"
        @close="closeInspector"
      />
    </div>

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
  container: workbench / inline-size;
  position: relative;
  min-width: 0;
  flex: 1;
  overflow: hidden;
  height: 100vh;
}

.gallery-container {
  container: gallery / inline-size;
  flex: 1;
  min-width: 0;
  padding: 14px 22px 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.inspector-resizer {
  width: 4px;
  flex: none;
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
  font-size: max(12px, 0.75rem);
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

.batch-btn.primary { background: var(--accent); color: var(--text-on-accent); border-color: var(--accent); }
.batch-btn.primary:hover:not(:disabled) { background: var(--accent-hover); }
.selection-command-bar.warning { background: var(--color-warning-bg-subtle); border-color: var(--color-warning); }
.batch-count { font-weight: 600; color: var(--accent); margin-right: auto; font-size: max(13px, 0.85rem); }
.warning .batch-count { color: var(--color-warning); }
.quick-link {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  margin-left: auto;
  font-size: max(13px, 0.8rem);
  background: transparent;
  color: var(--accent);
  padding: 2px 4px;
}
.quick-link:hover { background: var(--accent-bg-subtle); }
.state-action { margin-top: 9px; min-height: 36px; }
.empty-state h3 { max-width: min(95%, 500px); overflow-wrap: anywhere; }
.empty-state, .no-workspace-state, .error-state { overflow-y: auto; justify-content: safe center; }
.inspector-slot {
  width: clamp(260px, var(--preview-width), calc(100% - 414px));
  flex: none;
  min-width: 0;
}
@container workbench (max-width: 860px) {
  .gallery-container { padding-inline: 12px; }
}
@container workbench (max-width: 720px) {
  .inspector-slot {
    position: absolute;
    z-index: 250;
    inset: 0 0 0 auto;
    width: min(328px, 94%);
    box-shadow: var(--shadow-modal);
  }
  .inspector-resizer { display: none; }
}
@container gallery (max-width: 560px) {
  .batch-btn { padding: 5px 7px; font-size: 13px; }
  .selection-command-bar { gap: 5px; padding: 6px; }
  .workspace-heading { gap: 6px; }
  .workspace-title-block h1 { font-size: 18px; }
}
</style>
