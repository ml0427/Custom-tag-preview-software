import { computed, ref, type ComputedRef } from 'vue';
import type { FileItem, Item } from '../api';
import { pathKey } from '../utils/pathKey';

export function useGallerySelection(
  filteredFileItems: ComputedRef<FileItem[]>,
  itemByPath: ComputedRef<Map<string, Item>>
) {
  const selectedFileItemPath = ref<string | null>(null);
  const selectedPaths = ref<string[]>([]);
  const rangeAnchor = ref<string | null>(null);

  // Visibility is independent of virtual scrolling: only the result set matters.
  const resultPaths = computed(() => new Set(filteredFileItems.value.map(file => file.path)));
  const visibleSelection = computed(() => selectedPaths.value.filter(path => resultPaths.value.has(path)));
  const hiddenCount = computed(() => selectedPaths.value.length - visibleSelection.value.length);

  const selectedItem = computed<Item | null>(() => {
    if (!selectedFileItemPath.value || !resultPaths.value.has(selectedFileItemPath.value)) return null;
    return itemByPath.value.get(pathKey(selectedFileItemPath.value)) ?? null;
  });

  const selectedItemsData = computed(() =>
    visibleSelection.value.flatMap(path => {
      const item = itemByPath.value.get(pathKey(path));
      return item ? [item] : [];
    })
  );

  const selectPath = (path: string) => {
    selectedPaths.value = [path];
    selectedFileItemPath.value = path;
    rangeAnchor.value = path;
  };

  const retainSelection = (paths: string[]) => {
    selectedPaths.value = paths;
    if (!selectedFileItemPath.value || !paths.includes(selectedFileItemPath.value)) {
      selectedFileItemPath.value = paths.at(-1) ?? null;
    }
    rangeAnchor.value = selectedFileItemPath.value;
  };

  const clearSelection = () => retainSelection([]);
  const keepVisible = () => retainSelection(visibleSelection.value);
  const removeSelectedPath = (path: string) => retainSelection(selectedPaths.value.filter(p => p !== path));

  // Only a complete directory listing can distinguish a departed file from
  // one that is still present but excluded by a view filter.
  const reconcileDirectory = (files: FileItem[]) => {
    if (!hiddenCount.value) return;
    const entries = new Map(files.map(file => [pathKey(file.path), file.path]));
    const previous = selectedPaths.value;
    const remaining = previous.flatMap(path => entries.get(pathKey(path)) ?? []);
    if (remaining.length !== previous.length || remaining.some((path, i) => path !== previous[i])) {
      retainSelection(remaining);
    }
  };

  const handleFileItemClick = (item: FileItem, event?: MouseEvent) => {
    if (event?.ctrlKey || event?.metaKey) {
      if (selectedPaths.value.includes(item.path)) {
        removeSelectedPath(item.path);
      } else {
        selectedPaths.value = [...selectedPaths.value, item.path];
        selectedFileItemPath.value = item.path;
        rangeAnchor.value = item.path;
      }
      return;
    }

    if (event?.shiftKey && rangeAnchor.value) {
      // Resolve the anchor against the current order, including after sorting or filtering.
      const list = filteredFileItems.value;
      const anchor = list.findIndex(file => file.path === rangeAnchor.value);
      const end = list.findIndex(file => file.path === item.path);
      if (anchor >= 0 && end >= 0) {
        selectedPaths.value = list.slice(Math.min(anchor, end), Math.max(anchor, end) + 1).map(file => file.path);
        selectedFileItemPath.value = item.path;
        return;
      }
    }
    selectPath(item.path);
  };

  return {
    selectedFileItemPath,
    selectedPaths,
    selectedItem,
    selectedItemsData,
    handleFileItemClick,
    hiddenCount,
    visibleSelection,
    keepVisible,
    reconcileDirectory,
    retainSelection,
    clearSelection,
    removeSelectedPath,
    selectPath,
  };
}
