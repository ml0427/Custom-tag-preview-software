import { nativeImage } from '../platform';
import { ref } from 'vue';
import { convertFileSrc } from '@tauri-apps/api/core';
import { api, type Item, type FileItem } from '../api';
import { useItemTypes } from './useItemTypes';
import { pathKey } from '../utils/pathKey';
import { ITEM_CATEGORIES_ENABLED } from '../featureFlags';

const ARCHIVE_EXTS = new Set(['zip', 'cbz', 'cbr', 'rar', '7z']);
const PAGE_COUNT_ARCHIVE_EXTS = new Set(['zip', 'cbz']);
const IMAGE_EXTS = new Set(['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp']);
const VIDEO_EXTS = new Set(['mp4', 'mkv', 'avi', 'mov', 'wmv']);
const AUDIO_EXTS = new Set(['mp3', 'flac', 'wav', 'ogg']);

export function useThumbnailLoader() {
  const { getTypeConfig, getTypeByExtension } = useItemTypes();
  const failedImages = ref(new Set<string>());

  const onImgError = (path: string) => {
    failedImages.value = new Set(failedImages.value).add(path);
  };

  const getDbItem = (item: FileItem, itemByPath: Map<string, Item>): Item | null => {
    return itemByPath.get(pathKey(item.path)) ?? null;
  };

  const hasCategoryAssigned = (item: FileItem, itemByPath: Map<string, Item>): boolean => {
    const dbItem = getDbItem(item, itemByPath);
    return hasUserCategory(dbItem);
  };

  const logThumbDebug = (event: string, payload: Record<string, unknown>) => {
    console.debug(`[thumbnail.${event}]`, payload);
  };

  const buildThumbCacheUrl = (token: string): string => {
    if (token.startsWith('data:image/')) return token;
    if (!/^[0-9a-f]{64}$/i.test(token)) throw new Error('縮圖識別碼無效');
    return convertFileSrc(token, 'comic-cache');
  };

  const cachedThumb = async (item: FileItem, itemByPath: Map<string, Item>): Promise<string> => {
    if (item.isDir) return '';
    const dbItem = getDbItem(item, itemByPath);

    if (dbItem?.id) {
      const ext = item.extension?.toLowerCase() ?? '';
      const canUseThumbCache = IMAGE_EXTS.has(ext) || ARCHIVE_EXTS.has(ext);
      if (dbItem.coverCachePath || canUseThumbCache) {
        try {
          const url = buildThumbCacheUrl(await api.ensureThumbCache(dbItem.id));
          return url;
        } catch (error) {
          logThumbDebug('load.cacheFallback', { id: dbItem.id, error });
          // cache 重建失敗，fallback 到 base64
        }
      }
      return await api.getCoverBase64(dbItem.id).catch(error => {
        logThumbDebug('load.base64Error', { id: dbItem.id, error });
        return '';
      });
    }

    // 當層項目仍在分頁讀取時，可直接按路徑預覽。
    const ext = item.extension?.toLowerCase() ?? '';
    if (ARCHIVE_EXTS.has(ext)) return await api.getZipCoverByPath(item.path).catch(() => '');
    if (IMAGE_EXTS.has(ext)) return await api.getImageBase64ByPath(item.path).catch(() => '');
    return '';
  };

  const loadThumbUrl = async (item: FileItem, itemByPath: Map<string, Item>, size?: number, search = false) => {
    if (search || item.settling) return '';
    const record = getDbItem(item, itemByPath);
    const useNative = !record?.coverCachePath && (record?.managed === false || (!record && !!size));
    const cached = useNative ? '' : await cachedThumb(item, itemByPath).catch(() => '');
    if (cached || !size) return cached;
    const url = await nativeImage(item.path,size,false).catch(() => '');
    return url || await nativeImage(item.path,size,true).catch(() => '');
  };

  const loadThumbFallbackUrl = async (item: FileItem, itemByPath: Map<string, Item>): Promise<string> => {
    if (item.isDir) return '';
    const dbItem = getDbItem(item, itemByPath);
    if (dbItem?.managed === false && !dbItem.coverCachePath) {
      return nativeImage(item.path, 48, true).catch(() => '');
    }
    if (dbItem?.id) {
      return await api.getCoverBase64(dbItem.id).catch(error => {
        logThumbDebug('fallback.base64Error', { id: dbItem.id, path: item.path, error });
        return '';
      });
    }

    const ext = item.extension?.toLowerCase() ?? '';
    if (ARCHIVE_EXTS.has(ext)) {
      return await api.getZipCoverByPath(item.path).catch(error => {
        logThumbDebug('fallback.zipPathError', { path: item.path, error });
        return '';
      });
    }
    if (IMAGE_EXTS.has(ext)) {
      return await api.getImageBase64ByPath(item.path).catch(error => {
        logThumbDebug('fallback.imagePathError', { path: item.path, error });
        return '';
      });
    }
    return '';
  };

  const canLoadArchivePageCount = (item: FileItem): boolean => {
    const ext = item.extension?.toLowerCase() ?? '';
    return !item.isDir && PAGE_COUNT_ARCHIVE_EXTS.has(ext);
  };

  const loadArchivePageCount = async (item: FileItem): Promise<number | null> => {
    if (!canLoadArchivePageCount(item)) return null;

    const entries = await api.getArchiveImagesByPath(item.path).catch(error => {
      logThumbDebug('pageCount.archiveError', { path: item.path, error });
      return [];
    });
    return entries.length > 0 ? entries.length : null;
  };

  const hasUserCategory = (dbItem: Item | null): boolean =>
    ITEM_CATEGORIES_ENABLED && !!dbItem?.category && dbItem.category !== 'default';

  const getIcon = (item: FileItem, itemByPath: Map<string, Item>): string => {
    const dbItem = getDbItem(item, itemByPath);
    if (item.isDir) {
      return '📁';
    }
    if (hasUserCategory(dbItem)) {
      return getTypeConfig(dbItem!.category).icon;
    }
    const ext = item.extension?.toLowerCase() ?? '';
    const matched = getTypeByExtension(ext);
    if (matched) return matched.icon;
    if (ARCHIVE_EXTS.has(ext)) return '📦';
    if (IMAGE_EXTS.has(ext)) return '🖼️';
    if (VIDEO_EXTS.has(ext)) return '🎬';
    if (ext === 'pdf') return '📄';
    if (AUDIO_EXTS.has(ext)) return '🎵';
    if (ext === 'exe') return '⚙️';
    if (['txt', 'md'].includes(ext)) return '📝';
    return '📄';
  };

  const getItemType = (item: FileItem, itemByPath: Map<string, Item>): string => {
    const dbItem = getDbItem(item, itemByPath);
    if (item.isDir) {
      return '資料夾';
    }
    if (hasUserCategory(dbItem)) {
      return getTypeConfig(dbItem!.category).displayName;
    }
    return item.extension?.toUpperCase() ?? '—';
  };

  const getTypeColor = (item: FileItem, itemByPath: Map<string, Item>): string | null => {
    const dbItem = getDbItem(item, itemByPath);
    if (item.isDir) {
      return null;
    }
    if (hasUserCategory(dbItem)) {
      return getTypeConfig(dbItem!.category).color ?? null;
    }
    return null;
  };

  return {
    onImgError,
    logThumbDebug,
    getDbItem,
    hasCategoryAssigned,
    buildThumbCacheUrl,
    loadThumbUrl,
    loadThumbFallbackUrl,
    canLoadArchivePageCount,
    loadArchivePageCount,
    getIcon,
    getItemType,
    getTypeColor,
  };
}
