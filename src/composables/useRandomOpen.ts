import { ref } from 'vue';
import type { FileItem } from '../api';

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
