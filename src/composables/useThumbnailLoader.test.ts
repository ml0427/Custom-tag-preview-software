import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useThumbnailLoader } from './useThumbnailLoader';
import { api } from '../api';
import { nativeImage } from '../platform';

vi.mock('../platform', () => ({ nativeImage: vi.fn() }));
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
  tags: [{ id: 7, name: 'Action' }],
  openCount: 0,
});

describe('useThumbnailLoader', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('uses Windows thumbnails for unmanaged files and during initial directory loading', async () => {
    const file = fileItem('C:/Library/book.zip');
    const items = new Map([[pathKey(file.path), { ...dbItem(file.path), managed: false }]]);
    const loader = useThumbnailLoader();
    vi.mocked(nativeImage).mockResolvedValueOnce('native').mockResolvedValueOnce('').mockResolvedValueOnce('icon');
    expect(await loader.loadThumbUrl(file, items, 32)).toBe('native');
    expect(await loader.loadThumbUrl(file, new Map(), 120)).toBe('icon');
    expect(nativeImage).toHaveBeenLastCalledWith(file.path, 120, true);
    expect(apiMock.ensureThumbCache).not.toHaveBeenCalled();
    expect(apiMock.getZipCoverByPath).not.toHaveBeenCalled();
    expect(apiMock.getCoverBase64).not.toHaveBeenCalled();
  });

  it('keeps explicitly chosen covers visible after switching to browse mode', async () => {
    const file = fileItem('C:/Library/book.zip');
    const items = new Map([[pathKey(file.path), { ...dbItem(file.path), managed: false, coverCachePath: 'page.png' }]]);
    apiMock.ensureThumbCache.mockResolvedValueOnce('data:image/jpeg;base64,custom');
    expect(await useThumbnailLoader().loadThumbUrl(file, items, 120)).toBe('data:image/jpeg;base64,custom');
    expect(nativeImage).not.toHaveBeenCalled();
  });

  it('looks up DB items with normalized path keys for list and grid views', () => {
    const loader = useThumbnailLoader();
    const itemByPath = new Map<string, Item>([
      [pathKey('C:/Library/book.zip'), dbItem('C:/Library/book.zip')],
    ]);

    const item = loader.getDbItem(fileItem('C:\\Library\\book.zip'), itemByPath);

    expect(item?.tags).toEqual([{ id: 7, name: 'Action' }]);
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

  it('uses only the opaque thumbnail token and does not expose the path or item ID', async () => {
    const item = fileItem('C:/Library/book.zip');
    const db = dbItem(item.path);
    const items = new Map([[pathKey(item.path), db]]);
    const token = 'b'.repeat(64);
    apiMock.ensureThumbCache.mockResolvedValueOnce(token);
    const loader = useThumbnailLoader();
    expect(await loader.loadThumbUrl(item, items)).toBe('http://comic-cache.localhost/' + token);
    expect(apiMock.ensureThumbCache).toHaveBeenCalledWith(db.id);
    expect(apiMock.getCoverBase64).not.toHaveBeenCalled();
    expect(() => loader.buildThumbCacheUrl('../other.png')).toThrow();
  });

  it('shows a read-only thumbnail in memory without a protocol call or a second extraction', async () => {
    const item = fileItem('C:/Library/book.zip');
    const db = { ...dbItem(item.path), coverCachePath: '001.webp' };
    const url = 'data:image/jpeg;base64,readOnly';
    apiMock.ensureThumbCache.mockResolvedValueOnce(url);
    expect(await useThumbnailLoader().loadThumbUrl(item, new Map([[pathKey(item.path), db]]))).toBe(url);
    expect(apiMock.getCoverBase64).not.toHaveBeenCalled();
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
