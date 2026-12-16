import { ref, watch, type Ref } from 'vue';
import type { FileItem } from '../api';
import { pathKey } from '../utils/pathKey';

// A folder picked in either gallery opens in the workspace. Keep only picks
// on the current branch, consuming each when we go back to its parent.
export function useRandomFolderReturn(source: Ref<string | null>) {
  const pending = new Set<string>();
  const returningFolder = ref<string | null>(null);

  const navigateDirectory = (path: string, random = false) => {
    if (random) pending.add(pathKey(path));
    source.value = path;
  };

  watch(source, (path, previous) => {
    const parent = path && pathKey(path);
    const child = previous && pathKey(previous);
    returningFolder.value = parent && child && pending.has(child)
      && child.slice(0, child.lastIndexOf('\\')) === parent ? previous : null;
    for (const key of pending) {
      if (!parent || (key !== parent && !parent.startsWith(key + '\\'))) pending.delete(key);
    }
  });
  return { navigateDirectory, returningFolder };
}

export function useRandomOpen(options: {
  getItems: () => readonly FileItem[];
  openItem: (item: FileItem) => void | Promise<void>;
  showToast: (message: string, type: 'info' | 'error') => void;
}) {
  const isRandomOpening = ref(false);

  const openRandomItem = async () => {
    if (isRandomOpening.value) return;
    const items = options.getItems();
    if (!items.length) {
      options.showToast('目前沒有可隨機開啟的項目', 'info');
      return;
    }

    const item = items[Math.floor(Math.random() * items.length)]!;
    isRandomOpening.value = true;
    try {
      await options.openItem(item);
    } catch (error) {
      options.showToast('隨機開啟失敗：' + String(error), 'error');
    } finally {
      isRandomOpening.value = false;
    }
  };

  return { isRandomOpening, openRandomItem };
}
