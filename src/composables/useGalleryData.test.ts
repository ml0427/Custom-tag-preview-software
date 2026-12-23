import { beforeEach, describe, expect, it, vi } from 'vitest';
import { nextTick, ref } from 'vue';
import { api, type FileItem, type Item, type Page, type DirectoryPage } from '../api';
import { singleTag } from '../utils/galleryFilters';
import { useGalleryData } from './useGalleryData';

vi.mock('../api', async importOriginal => {
  const actual = await importOriginal<typeof import('../api')>();
  return {
    ...actual,
    api: {
      listDirFiles: vi.fn(),
      indexLocalFingerprints: vi.fn().mockResolvedValue(undefined),
      getItemByPath: vi.fn(),
      getFolderRulePreset: vi.fn(),
      getItemTypes: vi.fn(),
      intakeNewItems: vi.fn(),
      getItems: vi.fn(),
      getDirectoryItems: vi.fn(),
    },
  };
});

const apiMock = vi.mocked(api);

const page = <T>(content: T[]): Page<T> => ({
  content,
  totalPages: 1,
  totalElements: content.length,
  number: 0,
  size: content.length,
});

const directory = (content: Item[], nextAfterId: number | null = null): DirectoryPage => ({
  content, nextAfterId,
});

const deferred = <T>() => {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((promiseResolve, promiseReject) => {
    resolve = promiseResolve;
    reject = promiseReject;
  });
  return { promise, resolve, reject };
};

const file = (name: string, fileSize: number, modifiedTime: string): FileItem => ({
  name,
  path: `C:/Library/${name}`,
  isDir: false,
  fileSize,
  modifiedTime,
  extension: 'zip',
});

const item = (overrides: Partial<Item>): Item => ({
  id: 1,
  path: 'C:/Library/book.zip',
  itemType: 'file',
  name: 'book',
  fileSize: 100,
  fileModifiedAt: Math.floor(new Date(2026, 4, 21, 23, 0).getTime() / 1000),
  coverCachePath: null,
  fingerprint: null,
  note: null,
  category: 'default',
  existsOnDisk: true,
  missingSince: null,
  lastSeenAt: '2026-05-21T15:00:00Z',
  openCount: 0,
  importAt: '2026-05-21T15:00:00Z',
  tags: [],
  ...overrides,
});

describe('useGalleryData', () => {
  it('preserves Taiwanese name ordering, stable ties and the original directory listing', () => {
    const frequent = ref(false);
    const gallery = useGalleryData(() => 'C:/Library', () => null, () => '', () => 'name', () => 'asc', () => frequent.value);
    const names = ['貓.zip', 'b.zip', 'A.zip', 'a.zip', '山.zip'];
    const files = names.map(name => file(name, 1, ''));
    gallery.fileItems.value = files;
    gallery.itemsData.value = files.map(({ path }) => item({ path, openCount: 2 }));
    const expected = [...names].sort((a, b) => a.localeCompare(b, 'zh-TW', { sensitivity: 'base' }));
    expect(gallery.filteredFileItems.value.map(f => f.name)).toEqual(expected);
    frequent.value = true;
    expect(gallery.filteredFileItems.value.map(f => f.name)).toEqual(expected);
    gallery.itemsData.value[0].openCount = 3;
    expect(gallery.filteredFileItems.value[0].name).toBe('貓.zip');
    expect(gallery.fileItems.value.map(f => f.name)).toEqual(names);
  });

  beforeEach(() => {
    vi.resetAllMocks();
    apiMock.getItemTypes.mockResolvedValue([]);
    apiMock.intakeNewItems.mockResolvedValue({ imported: [], matches: [] });
  });

  it('does not query the entire catalog before the startup source is known', async () => {
    const path = ref<string | null>(null);
    const gallery = useGalleryData(() => path.value, () => null, () => '', () => 'name', () => 'asc');
    await gallery.loadAll();
    expect(apiMock.getItems).not.toHaveBeenCalled();
    expect(apiMock.getDirectoryItems).not.toHaveBeenCalled();
    expect(apiMock.listDirFiles).not.toHaveBeenCalled();
    path.value = 'C:/Library';
    apiMock.listDirFiles.mockResolvedValue([]);
    apiMock.getDirectoryItems.mockResolvedValue(directory([]));
    await gallery.loadAll();
    expect(apiMock.getItems).not.toHaveBeenCalled();
    expect(apiMock.getDirectoryItems).toHaveBeenCalledExactlyOnceWith('C:/Library');
    expect(gallery.externalChangesReady.value).toBe(true);
  });

  it('imports only new paths while keeping edits, missing files and moves pending', async () => {
    const moved = file('renamed.zip', 20, '2026-05-21 09:00');
    const fresh = file('new.zip', 15, '2026-05-21 09:00');
    const changed = { ...file('book.zip', 100, '2026-05-21 23:00'), modifiedSeconds: item({}).fileModifiedAt! + 1 };
    const old = item({ id: 2, path: 'C:/Library/old.zip', fileSize: 20 });
    const missing = item({ id: 3, path: 'C:/Library/gone.zip' });
    const imported = item({ id: 4, path: fresh.path, fileSize: 15 });
    apiMock.listDirFiles.mockResolvedValueOnce([moved, fresh, changed]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(directory([old, missing, item({})]));
    apiMock.intakeNewItems.mockResolvedValueOnce({ imported: [imported], matches: [
      { path: moved.path, originals: [{ id: old.id, path: old.path, verified: true }] },
    ] });
    const gallery = useGalleryData(() => 'C:/Library', () => null, () => '', () => 'name', () => 'asc');
    await gallery.loadAll();
    await vi.waitFor(() => expect(gallery.externalChangesReady.value).toBe(true));
    expect(apiMock.intakeNewItems).toHaveBeenCalledWith([moved.path, fresh.path], []);
    expect(gallery.itemsData.value.map(i => i.id)).toEqual([2, 3, 1, 4]);
    expect(gallery.externalChanges.value.map(c => c.kind)).toEqual(['relocated', 'modified', 'missing']);
    expect(apiMock.indexLocalFingerprints).toHaveBeenCalledWith([4]);
  });

  it('limits automatic tagging to the assigned preset and its extensions', async () => {
    const rules = [{ name: 'books', matchType: 'contains', pattern: 'book', tagName: 'read' }];
    apiMock.getItemTypes.mockResolvedValueOnce([{ id: 5, name: 'library', icon: '', displayName: 'Library',
      isBuiltin: false, color: null, example: '', tagRules: rules, extensions: ['zip'] }]);
    apiMock.getItemByPath.mockResolvedValueOnce(item({ itemType: 'folder', path: 'C:/Library' }));
    apiMock.getFolderRulePreset.mockResolvedValueOnce({ folderItemId: 1, presetTypeId: 5,
      presetName: 'library', presetDisplayName: 'Library', presetIcon: '',
      applyToFiles: false, applyToSubfolders: false, fileExtensions: [] });
    apiMock.listDirFiles.mockResolvedValueOnce([file('book.ZIP', 2, ''), file('book.txt', 3, '')]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(directory([]));
    const gallery = useGalleryData(() => 'C:/Library', () => null, () => '', () => 'name', () => 'asc');
    await gallery.loadAll();
    await vi.waitFor(() => expect(gallery.externalChangesReady.value).toBe(true));
    expect(apiMock.intakeNewItems).toHaveBeenCalledWith(['C:/Library/book.ZIP'], rules);
    expect(apiMock.intakeNewItems).toHaveBeenCalledWith(['C:/Library/book.txt'], []);
  });

  it('loads filesystem and database items, then sorts the visible list', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([
      file('B.zip', 20, '2026-05-21 09:00'),
      file('A.zip', 10, '2026-05-21 10:00'),
    ]);
    apiMock.getDirectoryItems.mockResolvedValue(directory([]));

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => '',
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();
    await nextTick();

    expect(apiMock.listDirFiles).toHaveBeenCalledWith('C:/Library');
    expect(gallery.filteredFileItems.value.map(item => item.name)).toEqual(['A.zip', 'B.zip']);
  });

  it('uses tagged database items as the visible list when tags are selected', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([
      file('untagged.zip', 20, '2026-05-21 09:00'),
    ]);
    apiMock.getItems.mockResolvedValueOnce(page([
      item({
        path: 'C:/Library/tagged.zip',
        name: 'tagged',
        fileSize: 30,
        tags: [{ id: 7, name: 'tagged', color: null }],
      }),
    ]));

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => singleTag(7),
      () => 'tag',
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();
    await nextTick();

    expect(gallery.filteredFileItems.value).toMatchObject([
      {
        name: 'tagged',
        path: 'C:/Library/tagged.zip',
        isDir: false,
      },
    ]);
  });

  it('keeps the backend order for a tagged page', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getItems.mockResolvedValueOnce(page([
      item({ id: 1, name: 'z-last' }),
      item({ id: 2, name: 'a-first' }),
    ]));

    const gallery = useGalleryData(
      () => null,
      () => singleTag(7),
      () => '',
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();

    expect(gallery.filteredFileItems.value.map(value => value.name)).toEqual(['z-last', 'a-first']);
  });

  it('uses a single direct-child query for metadata, tags and change detection', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([
      file('first.zip', 20, '2026-05-21 09:00'),
      file('later.zip', 30, '2026-05-21 10:00'),
    ]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(directory([
      item({ path: 'C:/Library/first.zip', name: 'first', fileSize: 20 }),
      item({ id: 2, path: 'C:/Library/later.zip', name: 'later', fileSize: 30,
        tags: [{ id: 9, name: 'later-tag', color: null }] }),
    ]));
    const gallery = useGalleryData(() => 'C:/Library', () => null, () => '', () => 'name', () => 'asc');
    await gallery.loadAll();

    expect(apiMock.getDirectoryItems).toHaveBeenCalledExactlyOnceWith('C:/Library');
    expect(apiMock.getItems).not.toHaveBeenCalled();
    expect(gallery.itemByPath.value.get('c:\\library\\later.zip')?.tags).toMatchObject([{ id: 9, name: 'later-tag' }]);
    expect(gallery.externalChangesReady.value).toBe(true);
  });

  it('filters frequent mode to opened items and sorts by open count descending', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([
      file('never.zip', 20, '2026-05-21 09:00'),
      file('often.zip', 20, '2026-05-21 09:00'),
      file('sometimes.zip', 20, '2026-05-21 09:00'),
    ]);
    apiMock.getDirectoryItems
      .mockResolvedValueOnce(directory([
        item({ id: 1, path: 'C:/Library/never.zip', name: 'never', openCount: 0 }),
        item({ id: 2, path: 'C:/Library/often.zip', name: 'often', openCount: 7 }),
        item({ id: 3, path: 'C:/Library/sometimes.zip', name: 'sometimes', openCount: 2 }),
      ]));

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => '',
      () => 'name',
      () => 'asc',
      () => true,
    );

    await gallery.loadAll();
    await nextTick();

    expect(gallery.filteredFileItems.value.map(item => item.name)).toEqual(['often.zip', 'sometimes.zip']);
  });

  it('applies search inside frequent mode results', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([
      file('Alpha.zip', 20, '2026-05-21 09:00'),
      file('Beta.zip', 20, '2026-05-21 09:00'),
    ]);
    apiMock.getDirectoryItems
      .mockResolvedValueOnce(directory([
        item({ id: 1, path: 'C:/Library/Alpha.zip', name: 'Alpha', openCount: 3 }),
        item({ id: 2, path: 'C:/Library/Beta.zip', name: 'Beta', openCount: 5 }),
      ]));

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => 'alpha',
      () => 'name',
      () => 'asc',
      () => true,
    );

    await gallery.loadAll();
    await nextTick();

    expect(gallery.filteredFileItems.value.map(item => item.name)).toEqual(['Alpha.zip']);
  });

  it('formats tagged view file mtimes with local time instead of UTC', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getItems.mockResolvedValueOnce(page([
      item({
        path: 'C:/Library/night.zip',
        name: 'night',
        fileModifiedAt: Math.floor(new Date(2026, 4, 21, 23, 0).getTime() / 1000),
        tags: [{ id: 7, name: 'tagged', color: null }],
      }),
    ]));

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => singleTag(7),
      () => '',
      () => 'date',
      () => 'asc',
    );

    await gallery.loadAll();
    await nextTick();

    expect(gallery.filteredFileItems.value[0].modifiedTime).toBe('2026-05-21 23:00');
  });

  it('advances direct-child pages by ID without querying unrelated subdirectories', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getDirectoryItems
      .mockResolvedValueOnce(directory([item({ id: 1, path: 'C:/Library/one.zip' })], 1))
      .mockResolvedValueOnce(directory([item({ id: 7, path: 'C:/Library/two.zip' })], 7))
      .mockResolvedValueOnce(directory([item({ id: 12, path: 'C:/Library/three.zip' })]));
    const gallery = useGalleryData(() => 'C:/Library', () => null, () => '', () => 'name', () => 'asc');
    await gallery.loadAll();
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(apiMock.getDirectoryItems.mock.calls).toEqual([['C:/Library'], ['C:/Library', 1], ['C:/Library', 7]]);
    expect(gallery.itemByPath.value.get('c:\\library\\three.zip')?.id).toBe(12);
    expect(gallery.externalChanges.value.map(c => c.kind)).toEqual(['missing', 'missing', 'missing']);
  });

  it('stops a background page chain when navigation supersedes its directory', async () => {
    const pending = deferred<DirectoryPage>();
    let path = 'C:/Old';
    apiMock.listDirFiles.mockResolvedValue([]);
    apiMock.getDirectoryItems
      .mockResolvedValueOnce(directory([item({ id: 1 })], 1))
      .mockReturnValueOnce(pending.promise)
      .mockResolvedValueOnce(directory([]));
    const gallery = useGalleryData(() => path, () => null, () => '', () => 'name', () => 'asc');
    await gallery.loadAll();
    path = 'C:/New';
    await gallery.loadAll();
    pending.resolve(directory([item({ id: 2 })], 2));
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(apiMock.getDirectoryItems.mock.calls).toEqual([['C:/Old'], ['C:/Old', 1], ['C:/New']]);
    expect(gallery.itemByPath.value.size).toBe(0);
    expect(gallery.externalChanges.value).toEqual([]);
    expect(gallery.externalChangesReady.value).toBe(true);
  });

  it('does not publish stale external changes from an older overlapping load', async () => {
    const firstFiles = deferred<FileItem[]>();
    const firstExternalItems = deferred<DirectoryPage>();
    const secondFiles = deferred<FileItem[]>();
    const secondExternalItems = deferred<DirectoryPage>();

    apiMock.listDirFiles
      .mockReturnValueOnce(firstFiles.promise)
      .mockReturnValueOnce(secondFiles.promise);
    apiMock.getDirectoryItems
      .mockReturnValueOnce(firstExternalItems.promise)
      .mockReturnValueOnce(secondExternalItems.promise);

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => '',
      () => 'name',
      () => 'asc',
    );

    const firstLoad = gallery.loadAll();
    const secondLoad = gallery.loadAll();

    firstFiles.resolve([file('ghost.zip', 20, '2026-05-21 09:00')]);
    firstExternalItems.resolve(directory([]));
    await firstLoad;
    await nextTick();

    expect(gallery.externalChangesReady.value).toBe(false);
    expect(gallery.externalChanges.value).toEqual([]);

    secondFiles.resolve([file('book.zip', 100, '2026-05-21 23:00')]);
    secondExternalItems.resolve(directory([
      item({ path: 'C:/Library/book.zip', name: 'book', fileSize: 100 }),
    ]));
    await secondLoad;
    await nextTick();

    expect(gallery.externalChangesReady.value).toBe(true);
    expect(gallery.externalChanges.value).toEqual([]);
    expect(gallery.filteredFileItems.value.map(item => item.name)).toEqual(['book.zip']);
  });

  it('clears rows and pagination together when there is no longer a source or tag view', async () => {
    let filter: ReturnType<typeof singleTag> | null = singleTag(7);
    const gallery = useGalleryData(() => null, () => filter, () => '', () => 'name', () => 'asc');
    apiMock.getItems.mockResolvedValueOnce({ ...page([item({})]), totalPages: 3, totalElements: 420 });
    await gallery.gotoTagPage(2);
    expect(gallery.tagPage.value).toBe(2);
    filter = null;
    await gallery.loadAll();
    expect(gallery.itemsData.value).toEqual([]);
    expect([gallery.tagPage.value, gallery.tagTotalPages.value, gallery.tagTotalCount.value]).toEqual([0, 1, 0]);
    expect(apiMock.getItems).toHaveBeenCalledTimes(1);
    expect(gallery.externalChangesReady.value).toBe(false);
  });

  it('hides old totals through a failed filter change and retries the new query from page zero', async () => {
    let filter = singleTag(7);
    const gallery = useGalleryData(() => null, () => filter, () => '', () => 'name', () => 'asc');
    const next = deferred<Page<Item>>();
    apiMock.getItems
      .mockResolvedValueOnce({ ...page([item({})]), totalPages: 12, totalElements: 2400 })
      .mockReturnValueOnce(next.promise)
      .mockResolvedValueOnce({ ...page([item({ id: 6 })]), totalPages: 4, totalElements: 800 });
    await gallery.gotoTagPage(1);
    const counts = () => [gallery.tagPage.value, gallery.tagTotalPages.value, gallery.tagTotalCount.value];
    expect(counts()).toEqual([1, 12, 2400]);
    filter = singleTag(8);
    const pending = gallery.loadAll();
    expect(gallery.isLoading.value).toBe(true);
    expect(gallery.itemsData.value).toEqual([]);
    expect(counts()).toEqual([0, 1, 0]);
    next.reject(new Error('unavailable'));
    await pending;
    expect(gallery.loadError.value).toBe('unavailable');
    expect(counts()).toEqual([0, 1, 0]);
    await gallery.refresh();
    expect(apiMock.getItems.mock.calls.map(args => [args[0], args[2]])).toEqual([[1, [7]], [0, [8]], [0, [8]]]);
    expect(counts()).toEqual([0, 4, 800]);
    expect(gallery.loadError.value).toBeNull();
  });

  it('retries the requested page and clamps it when its last item is removed', async () => {
    const gallery = useGalleryData(() => null, () => singleTag(7), () => '', () => 'name', () => 'asc');
    const last = { ...page([item({ id: 401 })]), totalPages: 3, totalElements: 401 };
    apiMock.getItems
      .mockResolvedValueOnce({ ...last, number: 0 })
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce({ ...last, number: 2 })
      .mockResolvedValueOnce({ ...page([]), number: 2, totalPages: 2, totalElements: 400 })
      .mockResolvedValueOnce({ ...page([item({ id: 400 })]), number: 1, totalPages: 2, totalElements: 400 })
      .mockResolvedValueOnce({ ...page([]), number: 1, totalPages: 0 })
      .mockResolvedValueOnce({ ...page([]), totalPages: 0 });
    await gallery.loadAll();
    await gallery.gotoTagPage(2);
    expect(gallery.itemsData.value).toEqual([]);
    expect(gallery.tagTotalPages.value).toBe(1);
    await gallery.refresh();
    expect(gallery.tagPage.value).toBe(2);
    await gallery.refresh();
    expect(gallery.tagPage.value).toBe(1);
    expect(gallery.tagTotalCount.value).toBe(400);
    expect(gallery.itemsData.value[0].id).toBe(400);
    await gallery.refresh();
    expect([gallery.tagPage.value, gallery.tagTotalPages.value, gallery.tagTotalCount.value]).toEqual([0, 1, 0]);
    expect(apiMock.getItems.mock.calls.map(args => args[0])).toEqual([0, 2, 2, 2, 1, 1, 0]);
  });

  it('retries a moving pick, then refreshes the resolved page without forcing the pick again', async () => {
    const gallery = useGalleryData(() => null, () => singleTag(7), () => '', () => 'name', () => 'asc', () => true);
    const result = { ...page([item({ id: 403 })]), number: 1, totalPages: 5, totalElements: 900 };
    apiMock.getItems.mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce(result).mockResolvedValueOnce(result);
    await gallery.gotoTagPage(2, 403);
    expect(gallery.tagTotalCount.value).toBe(0);
    await gallery.refresh();
    expect(gallery.tagPage.value).toBe(1);
    expect(gallery.itemsData.value[0].id).toBe(403);
    await gallery.refresh();
    expect(apiMock.getItems.mock.calls.map(args => [args[0], args[12]])).toEqual([[2, 403], [2, 403], [1, undefined]]);
  });

  it('does not let an older tag page overwrite a newer page request', async () => {
    const firstPage = deferred<Page<Item>>();
    const secondPage = deferred<Page<Item>>();
    apiMock.getItems.mockImplementation(async (pageNumber = 0) => (
      pageNumber === 1 ? firstPage.promise : secondPage.promise
    ));

    const gallery = useGalleryData(
      () => null,
      () => singleTag(7),
      () => '',
      () => 'name',
      () => 'asc',
    );

    const firstLoad = gallery.gotoTagPage(1);
    const secondLoad = gallery.gotoTagPage(2);
    firstPage.resolve(page([item({ id: 1, name: 'old' })]));
    await firstLoad;
    expect(gallery.itemsData.value).toEqual([]);

    secondPage.resolve(page([item({ id: 2, name: 'new' })]));
    await secondLoad;
    expect(gallery.itemsData.value.map(value => value.name)).toEqual(['new']);
    expect(gallery.isLoading.value).toBe(false);
  });

  it('exposes directory failures without manufacturing missing entries', async () => {
    apiMock.listDirFiles.mockRejectedValueOnce(new Error('permission denied'));
    apiMock.getDirectoryItems.mockResolvedValue(directory([
      item({ path: 'C:/Library/missing.zip', name: 'missing' }),
    ]));

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => '',
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();

    expect(gallery.loadError.value).toBe('無法讀取目錄：permission denied');
    expect(gallery.externalChanges.value).toEqual([]);
    expect(gallery.externalChangesReady.value).toBe(false);
  });

  it('searches filesystem entries through database names, tags, and notes', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([file('placeholder.zip', 20, '2026-05-21 09:00')]);
    apiMock.getDirectoryItems
      .mockResolvedValueOnce(directory([item({
        path: 'C:/Library/placeholder.zip',
        name: 'archived-name',
        note: 'needle in note',
        tags: [{ id: 8, name: 'topic-tag', color: null }],
      })]));

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => 'needle',
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();

    expect(gallery.filteredFileItems.value.map(value => value.name)).toEqual(['placeholder.zip']);
  });

  it('ignores file extensions for plain terms but searches them when a dot is entered', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([
      file('plain.zip', 20, ''),
      file('zebra.zip', 20, ''),
      file('z.zip', 20, ''),
      file('plain.txt', 20, ''),
      file('.z', 20, ''),
    ]);
    apiMock.getDirectoryItems.mockResolvedValue(directory([]));
    const query = ref('Z');
    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => query.value,
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();
    expect(gallery.filteredFileItems.value.map(value => value.name)).toEqual(['.z', 'z.zip', 'zebra.zip']);

    query.value = '.zip';
    expect(gallery.filteredFileItems.value.map(value => value.name)).toEqual(['plain.zip', 'z.zip', 'zebra.zip']);
  });

  it('sends tag search and ordering to the backend before pagination', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getItems.mockResolvedValueOnce({
      ...page([item({ id: 3, name: 'unmatched-name', note: 'needle note', fileSize: 42 })]),
      totalPages: 3,
    });

    const gallery = useGalleryData(
      () => null,
      () => singleTag(7),
      () => 'needle',
      () => 'size',
      () => 'desc',
    );

    await gallery.loadAll();

    expect(apiMock.getItems).toHaveBeenCalledWith(
      0,
      200,
      [7],
      'fileSize',
      'desc',
      undefined,
      undefined,
      false,
      'needle',
      undefined,
      [],
      [],
      undefined,
    );
    expect(gallery.filteredFileItems.value.map(value => value.name)).toEqual(['unmatched-name']);
    expect(gallery.tagTotalPages.value).toBe(3);
  });

  it('applies combined filters to each request and keeps the full result count', async () => {
    apiMock.getItems.mockResolvedValue({ ...page([item({})]), totalElements: 430, totalPages: 3 });
    const gallery = useGalleryData(
      () => null, () => ({ all: [1, 3], any: [5, 7], exclude: [10] }),
      () => 'keyword', () => 'date', () => 'desc',
    );
    await gallery.loadAll();
    await gallery.gotoTagPage(2);
    expect(apiMock.getItems).toHaveBeenLastCalledWith(2, 200, [1, 3], 'fileModifiedAt', 'desc',
      undefined, undefined, false, 'keyword', undefined, [5, 7], [10], undefined);
    expect(gallery.tagTotalCount.value).toBe(430);
  });

  it('asks the backend for descending open-count order in frequent tag mode', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getItems.mockResolvedValueOnce(page([item({ id: 4, openCount: 2 })]));

    const gallery = useGalleryData(
      () => null,
      () => singleTag(7),
      () => '',
      () => 'name',
      () => 'asc',
      () => true,
    );

    await gallery.loadAll();

    expect(apiMock.getItems).toHaveBeenCalledWith(
      0,
      200,
      [7],
      'openCount',
      'desc',
      undefined,
      undefined,
      false,
      undefined,
      true,
      [],
      [],
      undefined,
    );
  });

  it('publishes the first external page before bounded background completion', async () => {
    const backgroundPage = deferred<DirectoryPage>();
    apiMock.listDirFiles.mockResolvedValueOnce([file('first.zip', 20, '2026-05-21 09:00')]);
    apiMock.getDirectoryItems
      .mockResolvedValueOnce(directory([item({ id: 1, path: 'C:/Library/first.zip' })], 1))
      .mockReturnValueOnce(backgroundPage.promise);

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => '',
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();
    expect(gallery.isLoading.value).toBe(false);
    expect(gallery.externalChangesReady.value).toBe(false);
    expect(apiMock.getDirectoryItems).toHaveBeenCalledWith('C:/Library', 1);

    backgroundPage.resolve(directory([item({ id: 9, path: 'C:/Library/later.zip', name: 'later' })]));
    await new Promise(resolve => setTimeout(resolve, 0));
    await nextTick();
    expect(gallery.itemByPath.value.get('c:\\library\\later.zip')?.id).toBe(9);
    expect(gallery.externalChangesReady.value).toBe(true);
  });

  it('surfaces a database page failure instead of treating it as an empty result', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getDirectoryItems.mockRejectedValue(new Error('database unavailable'));

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => '',
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();

    expect(gallery.loadError.value).toBe('database unavailable');
    expect(gallery.externalChangesReady.value).toBe(false);
  });

  it('surfaces an external background failure and keeps changes unready', async () => {
    const backgroundPage = deferred<DirectoryPage>();
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getDirectoryItems
      .mockResolvedValueOnce(directory([item({ id: 1, path: 'C:/Library/first.zip' })], 1))
      .mockReturnValueOnce(backgroundPage.promise);

    const gallery = useGalleryData(
      () => 'C:/Library',
      () => null,
      () => '',
      () => 'name',
      () => 'asc',
    );

    await gallery.loadAll();
    expect(gallery.externalChangesReady.value).toBe(false);

    backgroundPage.reject(new Error('external page unavailable'));
    await new Promise(resolve => setTimeout(resolve, 0));

    expect(gallery.loadError.value).toBe('外部變更載入失敗：external page unavailable');
    expect(gallery.externalChangesReady.value).toBe(false);
  });
});
