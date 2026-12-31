<script setup lang="ts">
import { useTagVisibility } from '../composables/useTagVisibility'
const showTags = useTagVisibility()
import { ref, computed, nextTick, onMounted, watch, onUnmounted } from 'vue';
import { api, type Item, type FileItem, type Tag } from '../api';
import PreviewPane from './PreviewPane.vue';
import FileExplorerTable from './FileExplorerTable.vue';
import ThumbnailGridView from './ThumbnailGridView.vue';
import ComicSlideReader from './ComicSlideReader.vue';
import { contextMenu, fileAction, isFileDrag, dropFiles } from '../composables/useFileOperations';
import { togglePin } from '../composables/useExplorer';
import type { Location } from '../utils/explorer';
import GalleryInfoBar from './GalleryInfoBar.vue';
import TagSyncIndicator from './TagSyncIndicator.vue';
import AppIcon from './AppIcon.vue';

import { useTagShortcuts } from '../composables/useTagShortcuts';
import { applyTags } from '../tagGroups';
import { emptyFilter, filterIds, filterKey, toggleFilterTag, type GalleryFilter, type TagFilter } from '../utils/galleryFilters';
import { useToast } from '../composables/useToast';
import { useGalleryData } from '../composables/useGalleryData';
import { useGallerySelection } from '../composables/useGallerySelection';
import { changeLayout, resizeIcons, currentLayout } from '../utils/explorer';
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
  returningFolder?: string | null;
  tagFilter?: TagFilter;
  state: Location;
  allTags: Tag[];
}>();

const emit = defineEmits<{
  (e: 'update:tagFilter', filter: TagFilter): void;
  (e: 'openTab'|'openWindow', path: string): void;
  (e: 'chooseFolder'): void;
  (e: 'openTags'): void;
  (e: 'navigateDir', path: string, random?: boolean): void;
  (e: 'jumpToTag', tagId: number): void;
  (e: 'showChanges', path: string): void;
  (e: 'folderRules', path: string): void;
  (e: 'rebuild', path: string): void;
  (e: 'directoryLoaded'): void;
  (e: 'itemUpdated'): void;
  (e: 'itemDeleted'): void;
  (e: 'tagsChanged'): void;
  (e: 'editRules', ruleName?: string): void;
}>();

const { show: showToast,confirm } = useToast();

const { sortBy, sortDir, viewMode, frequentMode, gallerySearch, density, coverSize, getScrollTop, setScrollTop } = useGalleryViewState(
  () => props.state
);

// Gallery logic composable
const {
  fileItems,
  searching,
  cancelSearch,
  isLoading,
  loadError,
  externalChanges,
  directoryWarnings,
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
  () => frequentMode.value,
  () => props.state.recursive
);

const tagFilterKey = computed(() => props.tagFilter ? filterKey(props.tagFilter) : null);
const scrollContextKey = computed(() => buildGalleryScrollContextKey({
  viewMode: viewMode.value,
  layout: currentLayout(props.state.view),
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
  selectedItemsData,
  handleFileItemClick,
  hiddenCount,
  visibleSelection,
  keepVisible,
  reconcileDirectory,
  clearSelection,
  retainSelection,
  selectPath,
} = useGallerySelection(filteredFileItems, itemByPath);

const previewPane = ref<InstanceType<typeof PreviewPane>>();
const isPreviewOpen = computed({
  get: () => props.state.view.pane === 'preview',
  set: (value: boolean) => { props.state.view.pane = value ? 'preview' : null; },
});
const quickOpen = ref(false);
const isBatchTagging = ref(false);
const { rememberTag } = useTagShortcuts();
const busy = computed(() => isBatchTagging.value || isBatchDeleting.value || isLoading.value);
const canBatch = computed(() => selectedPaths.value.length > 0 && !busy.value && !loadError.value && !hiddenCount.value);

const changeTag = async (input: Tag | string, add: boolean) => {
  if (!showTags.value || !canBatch.value || !externalChangesReady.value) return;
  const ids = selectedItemsData.value.map(item => item.id);
  if (ids.length !== selectedPaths.value.length) {
    showToast('部分項目已變動，請重新整理後再試。', 'error');
    return;
  }
  isBatchTagging.value = true;
  try {
    if (typeof input === 'string') {
      // Create a catalog entry only when at least one item accepts the new tag.
      await applyTags([...visibleSelection.value], [], 'add', input);
    } else {
      const changed = await api.setItemsTag(ids, input.id, add);
      if (add) rememberTag(input.id);
      showToast('已為 ' + changed + ' 個項目' + (add ? '加上' : '移除') + '「' + input.name + '」', 'success');
    }
  } catch (error) {
    showToast('部分或全部標籤未能更新：' + String(error), 'error', 10000);
  } finally {
    emit('tagsChanged');
    emit('itemUpdated');
    isBatchTagging.value = false;
  }
};

const batchDelete = async () => {
  if (!canBatch.value) return;
  const paths = [...selectedPaths.value];
  isBatchDeleting.value = true;
  try {
    await fileAction('trash',paths,props.sourcePath);
  } finally {
    isBatchDeleting.value = false;
  }
};


const readerItem = ref<Item | null>(null);
const pendingReveal = ref<string | null>(null);
type ScrollRestorableView = {
  rename: (item: FileItem) => void;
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

const findItemForFile = (fileItem: FileItem) => itemByPath.value.get(pathKey(fileItem.path));

const createReaderItemFromFile = (fileItem: FileItem): Item => ({
  id: 0,
  path: fileItem.path,
  itemType: 'file',
  name: fileItem.name,
  fileSize: fileItem.fileSize,
  fileModifiedAt: null,
  coverCachePath: null,
  fingerprint: null,
  category: null,
  existsOnDisk: true,
  missingSince: null,
  lastSeenAt: null,
  openCount: 0,
  importAt: '',
  tags: [],
});

const resolveItem = async (fileItem: FileItem): Promise<Item | null> => {
  const existing = findItemForFile(fileItem);
  if (existing) return existing;

  try {
    const item = await api.getItemByPath(fileItem.path);
    if (!item) throw new Error('項目已不存在');
    return item;
  } catch (e: any) {
    showToast('讀取失敗：' + (e?.message ?? e), 'error');
    return null;
  }
};

const openReaderForFileItem = async (fileItem: FileItem): Promise<boolean> => {
  const existing = findItemForFile(fileItem);
  if (!fileItem.isDir && !isReadableArchiveItem(fileItem)) return false;

  if (!fileItem.isDir) {
    captureGalleryScrollPosition();
    readerItem.value = createReaderItemFromFile(fileItem);
    return true;
  }

  const dbItem = existing ?? await resolveItem(fileItem);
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

  try { await openSystemFile(item.path); }
  catch (error) { showToast('無法開啟檔案：' + String(error),'error'); }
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
  const dbItem = await resolveItem(fileItem);
  if (!dbItem) return;
  try {
    const updated=await api.renameItem(dbItem.id, newName);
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

const handleDelete = (fileItem: FileItem) => fileAction('trash',[fileItem.path],props.sourcePath);

const previewTab = ref<'info' | 'edit'>('info');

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
  const dbItem = await resolveItem(fileItem);
  if (!dbItem) return;

  if (!itemByPath.value.has(pathKey(dbItem.path))) {
    await loadAll();
  }
  openPreviewEdit(dbItem);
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

const currentFilter = computed<GalleryFilter>(() => ({
  tags: props.tagFilter ?? emptyFilter(),
  search: gallerySearch.value.trim(),
  frequent: frequentMode.value,
}));
const activeTagIds = computed(() => filterIds(currentFilter.value.tags));
const isSingleRequiredTag = computed(() => props.tagFilter?.all.length === 1 && activeTagIds.value.length === 1);
const hasCollection = computed(() => !!props.sourcePath || !!props.tagFilter);
const readOnlySearch = computed(() => !!props.sourcePath && !!gallerySearch.value.trim());
const totalCount = computed(() => props.tagFilter ? tagTotalCount.value : readOnlySearch.value ? filteredFileItems.value.length : fileItems.value.length);
const totalSizeLabel = computed(() => {
  const selected = new Set(visibleSelection.value);
  const total = filteredFileItems.value.reduce((s, item) => s + (selected.size && !selected.has(item.path) ? 0 : item.fileSize ?? 0), 0);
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

const emptyState = computed(() => {
  const term = currentFilter.value.search;
  if (term) return { title: '找不到符合「' + term + '」的項目', hint: '試試其他關鍵字，或清除目前的篩選條件。', label: '清除篩選', action: clearFilters };
  if (frequentMode.value) return { title: '沒有符合條件的常用項目', hint: '開啟過的內容會依使用次數排列。', label: '關閉常用', action: clearSearch };
  if (props.tagFilter) {
    return {
      title: isSingleRequiredTag.value ? '這個標籤尚未套用到任何可顯示的項目' : activeTagIds.value.length ? '沒有符合這組標籤的項目' : '還沒有已貼標籤的項目',
      hint: activeTagIds.value.length ? '可以移除部分條件，或重新選擇標籤。' : '在目錄中貼上標籤，或從已有標籤的資料夾重建索引。',
      label: activeTagIds.value.length ? '返回標籤列表' : '開啟資料夾',
      action: () => { if (activeTagIds.value.length) { clearFilters(); emit('openTags'); } else emit('chooseFolder'); },
    };
  }
  return { title: '此資料夾目前沒有檔案', hint: '可以回到上一層，或選擇其他工作目錄。', label: parentPath.value ? '返回上一層' : '開啟資料夾', action: () => parentPath.value ? goUp() : emit('chooseFolder') };
});

const {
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
  readItem: api.getItemByPath,
  reloadItems: refresh,
  onError: error => showToast('無法載入詳情：' + String(error), 'error'),
});

const openDetails = (item: FileItem) => {
  quickOpen.value = false;
  return showDetails(item);
};
async function clearAllTags(){
 const paths=[...visibleSelection.value]
 if(!canBatch.value||!externalChangesReady.value||!paths.length||!showTags.value||!await confirm('清除選取的 '+paths.length+' 個項目的全部標籤？'))return
 try{await applyTags(paths,[],'clear');await refresh();emit('tagsChanged')}
 catch(e){showToast(String(e),'error')}
}
const openQuickTags = async () => {
  if (!showTags.value || !canBatch.value) return;
  previewTab.value = 'info';
  quickOpen.value = true;
  isPreviewOpen.value = true;
  await nextTick();
  previewPane.value?.focusTags();
};
const toggleEditing = () => {
  quickOpen.value = false;
  previewTab.value = previewTab.value === 'edit' ? 'info' : 'edit';
};
const paneItems = computed(() => {
  const selected = new Set(visibleSelection.value);
  return filteredFileItems.value.filter(item => selected.has(item.path));
});
const resetPreview = () => {
  quickOpen.value = false;
  previewTab.value = 'info';
};
watch(isPreviewOpen, open => { if (!open) resetPreview(); });
const changePage = (page: number) => {
  if (busy.value || loadError.value || page < 0 || page >= tagTotalPages.value) return;
  clearSelection();
  return gotoTagPage(page);
};
watch(() => selectedPaths.value.length, count => {
  if (!count) quickOpen.value = false;
});
watch(selectedPaths, paths => { props.state.selected = paths }, { flush: 'sync' });
watch(fileItems, files => {
  if (!props.sourcePath || props.tagFilter || readOnlySearch.value || isLoading.value || loadError.value) return;
  reconcileDirectory(files);
});
watch(() => props.state, (state, old) => {
  retainSelection(state.selected);
  pendingReveal.value = state.path !== old.path ? props.returningFolder ?? null : null;
  resetPreview();
}, { immediate: false });
const loadLocation = () => props.tagFilter ? gotoTagPage(props.state.page) : loadAll();
watch([() => props.state, tagFilterKey, gallerySearch, sortBy, sortDir, frequentMode, () => props.state.recursive],
  ([location, filter, query, , , , recursive], [old, oldFilter, oldQuery, , , , oldRecursive]) => {
    if (location !== old) return void loadLocation();
    if (query !== oldQuery || filter !== oldFilter) {
      props.state.page = 0;
      clearSelection();
    }
    if (filter !== null || query !== oldQuery || (query && recursive !== oldRecursive)) void loadAll();
  });
watch(tagPage, page => { if (!isLoading.value) props.state.page = page });
watch(externalChangesReady, ready => {
  if (ready && props.sourcePath && !readOnlySearch.value) emit('directoryLoaded');
});
onMounted(() => {
  retainSelection(props.state.selected);
  void loadLocation();
});
onUnmounted(() => { stopResizing(); cancelSearch() });
const command = async (action: string, target?: FileItem) => {
  if (action === 'all') return retainSelection(filteredFileItems.value.map(item => item.path));
  if (action === 'random') return openRandomItem();
  if (action === 'trash') return batchDelete();
  if (action === 'quickTags') return openQuickTags();
  if (action === 'rules' && props.sourcePath && !target) return emit('folderRules', props.sourcePath);
  if (action === 'rebuild' && props.sourcePath && !target) return emit('rebuild', props.sourcePath);
  if (action === 'pin' && props.sourcePath && !target) return togglePin(props.sourcePath);
  const item = target ?? filteredFileItems.value.find(file => file.path === (action==='read'?visibleSelection.value[0]:selectedFileItemPath.value));
  if (item) {
    if (action === 'open') return handleFileItemDblClick(item);
    if (action === 'openTab' && item.isDir) return emit('openTab', item.path);
    if (action === 'openWindow' && item.isDir) return emit('openWindow', item.path);
    if (action === 'pin' && item.isDir) return togglePin(item.path);
    if (action === 'rules') return emit('folderRules', item.path);
    if (action === 'rebuild') return emit('rebuild', item.path);
    if (action === 'read') return handleReadFileItem(item);
    if (action === 'editTags') {
      if (selectedPaths.value.length > 1) return openQuickTags();
      else await handleContextDetail(item);
      return;
    }
    if (action === 'rename') {
      await revealSelection(item.path);
      await nextTick();
      getActiveGalleryView()?.rename(item);
      return;
    }
  }
  if (['copy','paste','copyPath','cut','properties','shortcut','newFolder'].includes(action))
    await fileAction(action,[...visibleSelection.value],props.sourcePath);
};
const blankMenu = async () => {
  clearSelection();
  if (!props.sourcePath) return;
  const action = await contextMenu([], props.sourcePath,false,undefined,showTags.value);
  if (action === 'fallback') showToast('無法載入 Windows 選單，請使用上方工具列。','error');
  else if (action) await command(action);
};
defineExpose({ refresh, clearSearch, command, canBatch });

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
        <div v-if="searching" class="searching" role="status">搜尋中 · {{ filteredFileItems.length }} 項 <button class="page-btn" @click="cancelSearch">停止搜尋</button></div>
        <GalleryInfoBar
          v-if="hasCollection && !loadError && (activeTagIds.length || gallerySearch || frequentMode)"
          :loading="isLoading"
          :count="filteredFileItems.length"
          :totalCount="totalCount"
          :paged="!!tagFilter && tagTotalPages > 1"
          :current="currentFilter"
          :tags="allTags"
          @clear="clearFilters"
          @remove="(group, id) => emit('update:tagFilter', toggleFilterTag(currentFilter.tags, group, id))"
        />

        <div v-if="!isLoading && !loadError && hiddenCount" class="selection-warning">
          <span class="batch-count" role="status">已選取的項目中有 {{ hiddenCount }} 項未顯示</span>
          <button v-if="gallerySearch.trim() || frequentMode" class="batch-btn" @click="clearSearch">顯示全部</button>
          <button class="batch-btn primary" @click="keepVisible">
            {{ visibleSelection.length ? '只保留可見的 ' + visibleSelection.length + ' 項' : '取消全部選取' }}
          </button>
        </div>

        <div v-if="directoryWarnings.length === 1" class="directory-warning" role="status">
          {{ directoryWarnings[0] }}
        </div>
        <details v-else-if="directoryWarnings.length" class="directory-warning" role="status">
          <summary>有 {{ directoryWarnings.length }} 則警告，仍可瀏覽 · 展開查看原因</summary>
          <div v-for="warning in directoryWarnings" :key="warning">{{ warning }}</div>
        </details>
        <div v-if="externalChangesReady && externalChanges.length" class="external-change-banner">
          <span class="external-change-text">
            偵測到 <strong>{{ externalChanges.length }}</strong> 筆外部更動
          </span>
          <button class="external-change-open" @click="sourcePath && emit('showChanges', sourcePath)">確認異動</button>
        </div>
      </div>

      <div class="table-wrapper" :data-ctp-dest="sourcePath"
        @contextmenu.prevent="blankMenu"
        @dragover="sourcePath && isFileDrag($event) && $event.preventDefault()"
        @drop="sourcePath && isFileDrag($event) && dropFiles($event, sourcePath)">
        <div v-if="!hasCollection" class="no-workspace-state">
          <span class="state-index"><AppIcon name="archive" :size="28" /></span>
          <h3>開啟資料夾即可瀏覽</h3>
          <p>從左側選擇磁碟，或直接開啟資料夾。</p>
          <button class="btn-primary state-action" @click="emit('chooseFolder')">開啟資料夾</button>
        </div>

        <div v-else-if="isLoading || (searching && !filteredFileItems.length)" class="loader">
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
          :view="state.view"
          :dir="sourcePath"
          :searchOnly="readOnlySearch"
          @action="command"
          @openTab="emit('openTab',$event)"
          @dropApplied="emit('itemUpdated')"
          :itemByPath="itemByPath"
          :selectedItemPath="selectedFileItemPath"
          :selectedPaths="selectedPaths"
          :searchQuery="gallerySearch"
          :sortBy="sortBy"
          :sortDir="sortDir"
          :scrollStateKey="scrollContextKey"
          :initialScrollTop="initialScrollTop"
          :isRandomOpening="isRandomOpening"
          @boxSelect="retainSelection"
          @click="handleGalleryItemClick"
          @dblclick="handleFileItemDblClick"
          @randomOpen="openRandomItem"
          @read="handleReadFileItem"
          @showDetails="openDetails"
          @detail="handleContextDetail"
          @editRules="handleEditRules"
          @folderRules="emit('folderRules', $event)"
          @rebuild="emit('rebuild', $event)"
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
          :view="state.view"
          :dir="sourcePath"
          :searchOnly="readOnlySearch"
          @action="command"
          @openTab="emit('openTab',$event)"
          @dropApplied="emit('itemUpdated')"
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
          @boxSelect="retainSelection"
          @click="handleGalleryItemClick"
          @dblclick="handleFileItemDblClick"
          @randomOpen="openRandomItem"
          @read="handleReadFileItem"
          @showDetails="openDetails"
          @tagClick="emit('jumpToTag', $event.id)"
          @detail="handleContextDetail"
          @editRules="handleEditRules"
          @folderRules="emit('folderRules', $event)"
          @rebuild="emit('rebuild', $event)"
          @rulesApplied="emit('itemUpdated'); emit('tagsChanged')"
          @rename="handleContextRename"
          @delete="handleDelete"
          @scrollPositionChange="handleScrollPositionChange"
        />
      </div>

      <div class="status-bar" v-if="hasCollection">
        <TagSyncIndicator v-if="active" />
        <div class="status-summary" role="status">
          <span>{{ tagFilter ? totalCount : filteredFileItems.length }} 個項目</span>
          <span v-if="selectedPaths.length">已選取 {{ selectedPaths.length }} 個項目</span>
          <span v-if="totalSizeLabel">{{ totalSizeLabel }}</span>
        </div>
        <button v-if="selectedPaths.length && !hiddenCount && !loadError && !isLoading" class="clear-selection"
          title="取消選取" aria-label="取消選取" @click="clearSelection"><AppIcon name="x" :size="14" /></button>
        <div class="pagination" v-if="tagFilter && !isLoading && !loadError && tagTotalPages > 1">
          <button class="page-btn" :disabled="busy || tagPage === 0" @click="changePage(tagPage - 1)" aria-label="上一頁">‹</button>
          <span class="page-info">{{ tagPage + 1 }} / {{ tagTotalPages }}</span>
          <button class="page-btn" :disabled="busy || tagPage >= tagTotalPages - 1" @click="changePage(tagPage + 1)" aria-label="下一頁">›</button>
        </div>
        <div class="view-tools">
          <button :aria-pressed="viewMode==='list'" title="詳細資料" @click="changeLayout(state.view, 'details')"><AppIcon name="list" :size="16"/></button>
          <button :aria-pressed="viewMode==='grid'" title="大圖示" @click="changeLayout(state.view, 'large')"><AppIcon name="grid" :size="16"/></button>
          <input :value="coverSize" type="range" min="60" max="300" step="5" aria-label="圖示大小" @input="resizeIcons(state.view, ($event.target as HTMLInputElement).valueAsNumber)"/>
        </div>
      </div>
    </div>

    <div
      v-if="isPreviewOpen"
      class="inspector-resizer"
      :class="{ 'is-resizing': isResizing }"
      @mousedown="startResizing"
    ></div>

    <div v-if="isPreviewOpen" class="inspector-slot" :style="{ '--preview-width': previewWidth + 'px' }">
      <PreviewPane ref="previewPane" :files="paneItems" :items="selectedItemsData" :itemByPath="itemByPath"
        :searchOnly="readOnlySearch" :allTags="allTags" :hidden="!!hiddenCount"
        :editing="previewTab === 'edit'" :quick="quickOpen" :busy="busy || !externalChangesReady"
        @clear="clearAllTags" @change="changeTag" @edit="toggleEditing" @open="openSystemFile"
        @tagClick="emit('jumpToTag', $event.id)"
        @updated="emit('itemUpdated')" @tagsChanged="emit('tagsChanged')" @close="isPreviewOpen = false" />
    </div>
    <ComicSlideReader
      :item="readerItem"
      @close="handleReaderClose"
    />
  </div>
</template>

<style scoped>
.directory-warning { overflow: auto; max-height: 22vh; padding: 9px 12px; background: var(--accent-bg-subtle); color: var(--content-primary); border-radius: var(--radius-sm); font-size: 0.8rem; overflow-wrap: anywhere; }
.directory-warning summary { cursor: pointer; font-weight: 600; }
.directory-warning div { margin-top: 6px; white-space: pre-wrap; }

.main-layout {
  display: flex;
  container: workbench / inline-size;
  position: relative;
  min-width: 0;
  flex: 1;
  overflow: hidden;
  min-height: 0;
}

.gallery-container {
  container: gallery / inline-size;
  flex: 1;
  min-width: 0;
  padding: 0 8px;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.inspector-resizer {
  width: 4px;
  flex: none;
  min-height: 0;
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

.searching { color:var(--content-secondary); font-size:13px; padding:5px; }
.view-tools { margin-left:auto; display:flex; align-items:center; gap:4px; }
.view-tools button { color:inherit; background:transparent; border-radius:4px; padding:4px; }
.view-tools button[aria-pressed="true"] { color:var(--accent); background:var(--accent-bg-subtle); }
.view-tools input { width:clamp(55px,9vw,128px); accent-color:var(--accent); }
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
  position: relative;
  flex: none;
  padding: 3px 6px;
  white-space: nowrap;
  border-top: 1px solid var(--line-default);
  font-size: 0.78rem;
  color: var(--text-secondary);
  display: flex;
  align-items: center;
  gap: 12px;
}

.status-summary {
  display: flex;
  gap: 12px;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: none;
}
.status-summary span { flex: none; }
.clear-selection {
  display: inline-flex;
  align-items: center;
  height: 24px;
  padding: 0 5px;
  background: transparent;
  border-radius: 4px;
  color: inherit;
  font: inherit;
}
.clear-selection:hover { background: var(--accent-bg-subtle); }
@container gallery (max-width: 720px) {
  .status-bar, .status-summary { gap: 6px; font-size: clamp(12px, 0.78rem, 14px); }
  .view-tools input { width: 60px; }
}
@container gallery (max-width: 530px) {
  .status-bar { padding-inline: 0; gap: 3px; }
  .clear-selection { padding-inline: 3px; }
  .view-tools { gap: 0; }
  .view-tools input { width: 50px; }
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

.selection-warning {
  position: relative;
  min-height: 42px;
  margin-top: 8px;
  padding: 7px 8px 7px 11px;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 7px;
  background: var(--color-warning-bg-subtle);
  border: 1px solid var(--color-warning);
  border-left-width: 2px;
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
.batch-btn.primary { background: var(--accent); color: var(--text-on-accent); border-color: var(--accent); }
.batch-btn.primary:hover:not(:disabled) { background: var(--accent-hover); }
.batch-count { font-weight: 600; color: var(--color-warning); margin-right: auto; font-size: max(13px, 0.85rem); }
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
  .selection-warning { gap: 5px; padding: 6px; }
  .workspace-heading { gap: 6px; }
  .workspace-title-block h1 { font-size: 18px; }
}
</style>
