import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useThumbnailLoader } from './useThumbnailLoader';
import { api } from '../api';
import type { FileItem, Item } from '../api';
import { pathKey } from '../utils/pathKey';

vi.mock('./useItemTypes', () => ({
  useItemTypes: () => ({
    getTypeConfig: (name?: string | null) => ({
      icon: name === 'comic' ? 'comic-icon' : 'default-icon',
      displayName: name === 'comic' ? '漫畫' : '一般',
      color: name === 'comic' ? '#f0b229' : null,
    }),
    getTypeByExtension: () => null,
  }),
}));

vi.mock('@tauri-apps/api/core', () => ({
  convertFileSrc: (path: string, protocol = 'asset') => `http://${protocol}.localhost/${path}`,
}));

vi.mock('../api', () => ({
  api: {
    getArchiveImagesByPath: vi.fn(),
    getZipCoverByPath: vi.fn(),
    getImageBase64ByPath: vi.fn(),
    ensureThumbCache: vi.fn(),
    getCoverBase64: vi.fn(),
  },
}));

const apiMock = vi.mocked(api);

const fileItem = (path: string): FileItem => ({
  name: path.split(/[\\/]/).pop() ?? path,
  path,
  isDir: false,
  fileSize: 100,
  modifiedTime: '2026-05-21 10:00',
  extension: 'zip',
});

const dbItem = (path: string): Item => ({
  id: 42,
  path,
  itemType: 'file',
  name: 'book',
  fileSize: 100,
  fileModifiedAt: 1_779_340_800,
  coverCachePath: null,
  fingerprint: null,
  note: null,
  category: 'comic',
  existsOnDisk: true,
  missingSince: null,
  lastSeenAt: '2026-05-21T10:00:00Z',
  importAt: '2026-05-21T10:00:00Z',
  tags: [{ id: 7, name: 'Action', color: '#f0b229' }],
  openCount: 0,
});

describe('useThumbnailLoader', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('looks up DB items with normalized path keys for list and grid views', () => {
    const loader = useThumbnailLoader();
    const itemByPath = new Map<string, Item>([
      [pathKey('C:/Library/book.zip'), dbItem('C:/Library/book.zip')],
    ]);

    const item = loader.getDbItem(fileItem('C:\\Library\\book.zip'), itemByPath);

    expect(item?.tags).toEqual([{ id: 7, name: 'Action', color: '#f0b229' }]);
  });

  it('uses physical file types without legacy category labels, colors, or icons', () => {
    const loader = useThumbnailLoader();
    const itemByPath = new Map<string, Item>([
      [pathKey('C:/Library/book.zip'), dbItem('C:/Library/book.zip')],
    ]);
    const item = fileItem('C:\\Library\\book.zip');

    expect(loader.hasCategoryAssigned(item, itemByPath)).toBe(false);
    expect(loader.getItemType(item, itemByPath)).toBe('ZIP');
    expect(loader.getTypeColor(item, itemByPath)).toBeNull();
    expect(loader.getIcon(item, itemByPath)).toBe('📦');
  });

  it('adds a stable cache-busting query to comic-cache thumbnail urls', () => {
    const loader = useThumbnailLoader();
    const item = {
      ...dbItem('C:/Library/book.zip'),
      id: 326,
      coverCachePath: '001.webp',
    };

    const url = loader.buildThumbCacheUrl(item);

    expect(url).toBe(
      'http://comic-cache.localhost/326.jpg?v=001.webp%7C1779340800%7CC%3A%2FLibrary%2Fbook.zip'
    );
  });

  it('uses the validated cache for tracked image and archive items without a custom cover', async () => {
    const loader = useThumbnailLoader();
    const item = fileItem('C:/Library/book.zip');
    const db = dbItem(item.path);
    const itemByPath = new Map<string, Item>([[pathKey(item.path), db]]);

    const url = await loader.loadThumbUrl(item, itemByPath);

    expect(apiMock.ensureThumbCache).toHaveBeenCalledWith(db.id);
    expect(apiMock.getCoverBase64).not.toHaveBeenCalled();
    expect(url).toContain('comic-cache.localhost/42.jpg?v=');
  });

  it('changes the cache URL when the content fingerprint changes', () => {
    const loader = useThumbnailLoader();
    const first = loader.buildThumbCacheUrl({ ...dbItem('C:/Library/book.zip'), fingerprint: 'fp-a' });
    const second = loader.buildThumbCacheUrl({ ...dbItem('C:/Library/book.zip'), fingerprint: 'fp-b' });

    expect(first).not.toBe(second);
    expect(first).toContain('fp-a');
    expect(second).toContain('fp-b');
  });

  it('loads the original path when no exact normalized DB path exists', async () => {
    apiMock.getZipCoverByPath.mockResolvedValueOnce('data:image/webp;base64,original');
    const loader = useThumbnailLoader();
    const itemByPath = new Map<string, Item>([
      [pathKey('C:/Other/book.zip'), dbItem('C:/Other/book.zip')],
    ]);

    const url = await loader.loadThumbUrl(fileItem('C:/Library/book.zip'), itemByPath);

    expect(apiMock.getZipCoverByPath).toHaveBeenCalledWith('C:/Library/book.zip');
    expect(apiMock.getCoverBase64).not.toHaveBeenCalled();
    expect(url).toBe('data:image/webp;base64,original');
  });

  it('counts readable zip archive pages from the archive image list', async () => {
    apiMock.getArchiveImagesByPath.mockResolvedValueOnce([
      'pages/001.jpg',
      'pages/002.jpg',
      'pages/003.png',
    ]);
    const loader = useThumbnailLoader();

    const count = await loader.loadArchivePageCount(fileItem('C:/Library/book.zip'));

    expect(apiMock.getArchiveImagesByPath).toHaveBeenCalledWith('C:/Library/book.zip');
    expect(count).toBe(3);
  });

  it('does not show an archive page count for folders, unsupported files, or empty archives', async () => {
    apiMock.getArchiveImagesByPath.mockResolvedValueOnce([]);
    const loader = useThumbnailLoader();

    expect(await loader.loadArchivePageCount({ ...fileItem('C:/Library'), isDir: true })).toBeNull();
    expect(await loader.loadArchivePageCount({ ...fileItem('C:/Library/readme.txt'), extension: 'txt' })).toBeNull();
    expect(await loader.loadArchivePageCount(fileItem('C:/Library/empty.zip'))).toBeNull();
    expect(apiMock.getArchiveImagesByPath).toHaveBeenCalledTimes(1);
  });

  it('identifies only zip and cbz archives as page-count candidates', () => {
    const loader = useThumbnailLoader();

    expect(loader.canLoadArchivePageCount(fileItem('C:/Library/book.zip'))).toBe(true);
    expect(loader.canLoadArchivePageCount({ ...fileItem('C:/Library/book.cbz'), extension: 'cbz' })).toBe(true);
    expect(loader.canLoadArchivePageCount({ ...fileItem('C:/Library/book.rar'), extension: 'rar' })).toBe(false);
    expect(loader.canLoadArchivePageCount({ ...fileItem('C:/Library'), isDir: true })).toBe(false);
  });
});
