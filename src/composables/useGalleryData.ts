import { searchDirectory } from '../platform';
import { ref, computed } from 'vue';
import { api, type DirectoryPage, type Item, type FileItem } from '../api';
import type { TagFilter } from '../utils/galleryFilters';
import { pathKey } from '../utils/pathKey';
import { computeExternalChanges } from './externalDiff';
import { finishDirectoryItems, type ExternalChange } from './useExternalChanges';

export type { ExternalChange, ExternalChangeKind } from './useExternalChanges';

const formatLocalMinute = (timestampSeconds: number): string => {
  const date = new Date(timestampSeconds * 1000);
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
};

type GallerySortBy = 'name' | 'size' | 'date';
type GallerySortDir = 'asc' | 'desc';

interface GalleryLoadContext {
  generation: number;
  path: string | null;
  search: string;
  sortBy: GallerySortBy;
  sortDir: GallerySortDir;
  frequentMode: boolean;
}

const nameCollator = new Intl.Collator('zh-TW', { sensitivity: 'base' });

const searchableName = (name: string, isDir: boolean, query: string): string => {
  if (isDir || query.includes('.')) return name;
  const extensionStart = name.lastIndexOf('.');
  return extensionStart > 0 ? name.slice(0, extensionStart) : name;
};

export function useGalleryData(
  sourcePath: () => string | null,
  getFilter: () => TagFilter | null,
  gallerySearch: () => string,
  sortBy: () => GallerySortBy,
  sortDir: () => GallerySortDir,
  frequentMode: () => boolean = () => false,
  recursive?: () => boolean,
) {
  const itemsData = ref<Item[]>([]);
  const fileItems = ref<FileItem[]>([]);
  const isLoading = ref(false);
  const loadError = ref<string | null>(null);
  const externalChanges = ref<ExternalChange[]>([]);
  const directoryWarnings = ref<string[]>([]);
  const externalChangesReady = ref(false);
  const tagPage = ref(0);
  const tagTotalPages = ref(1);
  const tagTotalCount = ref(0);
  const TAG_PAGE_SIZE = 200;
  let loadGeneration = 0;
  const searching = ref(false);
  let request: AbortController | undefined;
  function cancelSearch() {
    request?.abort();
    request = undefined;
    searching.value = false;
  }
  // The retry destination is not the last successfully rendered page.
  let requestedTagPage: { page: number; focusItemId?: number } = { page: 0 };

  const itemByPath = computed(() => {
    const index = new Map<string, Item>();
    for (const item of itemsData.value) index.set(pathKey(item.path), item);
    return index;
  });

  const filteredFileItems = computed(() => {
    const filter = getFilter();
    const base: FileItem[] = filter != null || (recursive && gallerySearch().trim())
      ? itemsData.value.map(item => {
        const ext = item.itemType === 'folder' ? '' : item.name.includes('.') ? item.name.split('.').pop() || '' : '';
        const mtime = item.fileModifiedAt ? formatLocalMinute(item.fileModifiedAt) : '';
        return {
          name: item.name,
          path: item.path,
          isDir: item.itemType === 'folder',
          fileSize: item.fileSize,
          modifiedTime: mtime,
          extension: ext,
        };
      })
      : fileItems.value;

    // The backend has already filtered and sorted the complete tag result
    // before pagination. Preserve that page order exactly.
    if (filter != null) return base;

    const q = gallerySearch().trim().toLowerCase();
    let items = base;
    if (q && !recursive) {
      // Filesystem mode keeps the real directory listing, but lets database
      // metadata make an otherwise unsearchable placeholder visible.
      items = items.filter(fileItem => {
        const dbItem = itemByPath.value.get(pathKey(fileItem.path));
        const searchable = [
          searchableName(fileItem.name, fileItem.isDir, q),
          dbItem && searchableName(dbItem.name, dbItem.itemType === 'folder', q),
          dbItem?.note,
          ...(dbItem?.tags.map(tag => tag.name) ?? []),
        ];
        return searchable.some(value => value?.toLowerCase().includes(q));
      });
    }

    if (frequentMode()) {
      const frequent: { item: FileItem; count: number }[] = [];
      for (const item of items) {
        const count = itemByPath.value.get(pathKey(item.path))?.openCount ?? 0;
        if (count > 0) frequent.push({ item, count });
      }
      frequent.sort((a, b) => b.count - a.count ||
        nameCollator.compare(a.item.name || '', b.item.name || ''));
      return frequent.map(entry => entry.item);
    }

    // Filesystem mode still sorts the current directory listing locally.
    const by = sortBy();
    const dir = sortDir();
    if (items === base) items = [...base];
    items.sort((a, b) => {
      let cmp = 0;
      if (by === 'name') {
        cmp = nameCollator.compare(a.name || '', b.name || '');
      } else if (by === 'size') {
        cmp = (a.fileSize ?? 0) - (b.fileSize ?? 0);
      } else if (by === 'date') {
        cmp = (a.modifiedTime ?? '').localeCompare(b.modifiedTime ?? '');
      }
      return dir === 'asc' ? cmp : -cmp;
    });

    return items;
  });

  const beginLoad = (): GalleryLoadContext => {
    cancelSearch();
    const context: GalleryLoadContext = {
      generation: ++loadGeneration,
      path: sourcePath(),
      search: gallerySearch().trim(),
      sortBy: sortBy(),
      sortDir: sortDir(),
      frequentMode: frequentMode(),
    };
    isLoading.value = true;
    loadError.value = null;
    tagPage.value = 0;
    tagTotalPages.value = 1;
    tagTotalCount.value = 0;
    externalChangesReady.value = false;
    externalChanges.value = [];
    directoryWarnings.value = [];
    return context;
  };

  const isCurrent = (context: GalleryLoadContext): boolean => context.generation === loadGeneration;

  const finishDirectory = async (
    context: GalleryLoadContext, path: string, first: DirectoryPage,
  ) => {
    try {
      const warnings = new Set(first.warnings);
      if (first.nextAfterId !== null) {
        const all = await finishDirectoryItems(path, first, () => isCurrent(context), warnings);
        if (!isCurrent(context)) return;
        // Publish once, instead of invalidating the grid and tag map on each page.
        itemsData.value = all;
      }
      directoryWarnings.value = [...warnings];
      externalChanges.value = computeExternalChanges(path, fileItems.value, itemsData.value);
      externalChangesReady.value = true;
    } catch (error) {
      if (!isCurrent(context)) return;
      const reason = error instanceof Error ? error.message : String(error);
      loadError.value = '外部變更載入失敗：' + reason;
    }
  };

  const gotoTagPage = async (page: number, focusItemId?: number) => {
    const filter = getFilter();
    if (!filter) return;
    requestedTagPage = { page, focusItemId };
    const context = beginLoad();
    const serverSortBy = context.frequentMode ? 'openCount'
      : context.sortBy === 'size' ? 'fileSize'
        : context.sortBy === 'date' ? 'fileModifiedAt' : 'name';
    const fetchPage = (number: number, focus?: number) => api.getItems(
      number, TAG_PAGE_SIZE, filter.all, serverSortBy,
      context.frequentMode ? 'desc' : context.sortDir,
      undefined, undefined, false, context.search || undefined,
      context.frequentMode ? true : undefined, filter.any, filter.exclude, focus,
    );
    try {
      let result = await fetchPage(page, focusItemId);
      if (focusItemId !== undefined) page = result.number;
      if (isCurrent(context) && page >= Math.max(1, result.totalPages)) {
        page = Math.max(0, result.totalPages - 1);
        requestedTagPage = { page };
        result = await fetchPage(page);
      }
      if (!isCurrent(context)) return;
      requestedTagPage = { page };
      itemsData.value = result.content;
      tagPage.value = page;
      tagTotalPages.value = Math.max(1, result.totalPages);
      tagTotalCount.value = result.totalElements;
      externalChangesReady.value = true;
    } catch (error) {
      if (!isCurrent(context)) return;
      itemsData.value = [];
      loadError.value = error instanceof Error ? error.message : String(error);
    } finally {
      if (isCurrent(context)) isLoading.value = false;
    }
  };

  const loadAll = async () => {
    if (getFilter()) {
      fileItems.value = [];
      itemsData.value = [];
      return gotoTagPage(0);
    }
    requestedTagPage = { page: 0 };
    const context = beginLoad();
    const path = context.path;
    if (!path) {
      fileItems.value = [];
      itemsData.value = [];
      isLoading.value = false;
      return;
    }
    if (recursive && context.search) {
      const controller = new AbortController();
      request = controller;
      const { signal } = controller;
      searching.value = true;
      isLoading.value = false;
      itemsData.value = [];
      fileItems.value = [];
      try {
        if (!signal.aborted) {
          const skipped = await searchDirectory(path, context.search, recursive(), batch => {
            if (!signal.aborted && isCurrent(context)) itemsData.value.push(...batch);
          }, signal);
          if (skipped && !signal.aborted) directoryWarnings.value = ['搜尋略過 ' + skipped + ' 個無法讀取的位置'];
        }
      } catch (error) {
        if (!signal.aborted && isCurrent(context)) loadError.value = String(error);
      } finally {
        if (isCurrent(context)) {
          searching.value = false;
          externalChangesReady.value = true;
        }
      }
      return;
    }
    try {
      const [files, first] = await Promise.all([
        api.listDirFiles(path).catch(error => {
          throw new Error('無法讀取目錄：' + (error instanceof Error ? error.message : String(error)));
        }),
        api.getDirectoryItems(path),
      ]);
      if (!isCurrent(context)) return;
      fileItems.value = files;
      itemsData.value = first.content;
      // Keep large folders browsable while any remaining direct children load.
      // Never report missing files from a partial or failed read.
      void finishDirectory(context, path, first);
    } catch (error) {
      if (!isCurrent(context)) return;
      fileItems.value = [];
      itemsData.value = [];
      loadError.value = error instanceof Error ? error.message : String(error);
    } finally {
      if (isCurrent(context)) isLoading.value = false;
    }
  };

  const refresh = () => getFilter() ? gotoTagPage(requestedTagPage.page, requestedTagPage.focusItemId) : loadAll();

  return {
    itemsData,
    searching,
    cancelSearch,
    fileItems,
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
  };
}
