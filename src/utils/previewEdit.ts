import type { Item } from '../api';
import type { Mode } from '../folderPolicy';
import { ITEM_CATEGORIES_ENABLED } from '../featureFlags';

export interface PreviewEditCapabilities {
  canEditName: boolean;
  canEditTags: boolean;
  canEditNote: boolean;
  canEditCategory: boolean;
  canEditFolderRules: boolean;
  canEditCoverImages: boolean;
}

export function getPreviewEditCapabilities(item: Item, mode: Mode = 'browse'): PreviewEditCapabilities {
  const isFolder = item.itemType === 'folder';
  const present = item.existsOnDisk !== false;
  const writable = present && (mode === 'tags' || mode === 'full');
  return {
    // 改名屬於檔案操作，是否需要搬移既有 .ctp 項目由後端判斷。
    canEditName: present,
    canEditTags: writable,
    canEditNote: writable,
    canEditCategory: ITEM_CATEGORIES_ENABLED && writable && !isFolder,
    canEditFolderRules: present && mode === 'full' && isFolder,
    canEditCoverImages: writable && !isFolder && /\.(zip|cbz)$/i.test(item.path),
  };
}
