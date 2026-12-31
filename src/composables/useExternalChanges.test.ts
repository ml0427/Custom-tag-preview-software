import { beforeEach, describe, expect, it, vi } from 'vitest';
import { effectScope } from 'vue';
import { api, type FileItem, type Item, type DirectoryPage } from '../api';
import { computeExternalChanges, useExternalChanges } from './useExternalChanges';
import { relocationLabel } from './externalDiff';

const confirm = vi.hoisted(() => vi.fn().mockResolvedValue(true));

vi.mock('../api', async importOriginal => {
  const actual = await importOriginal<typeof import('../api')>();
  return {
    ...actual,
    api: {
      listDirFiles: vi.fn(),
      getDirectoryItems: vi.fn(),
      removeMissing: vi.fn(),
      dismissMove: vi.fn(),
      confirmExternalMove: vi.fn(),
      acceptExternalModification: vi.fn(),
    },
  };
});

vi.mock('./useToast', () => ({
  useToast: () => ({
    show: vi.fn(),
    confirm,
  }),
}));

const apiMock = vi.mocked(api);

const fileItem = (overrides: Partial<FileItem>): FileItem => ({
  name: 'book.zip',
  path: 'C:/Library/book.zip',
  isDir: false,
  fileSize: 1024,
  modifiedTime: '2026-05-21T10:00:00.000Z',
  extension: 'zip',
  ...overrides,
});

const dbItem = (overrides: Partial<Item>): Item => ({
  id: 1,
  path: 'C:/Library/book.zip',
  itemType: 'file',
  name: 'book',
  fileSize: 1024,
  fileModifiedAt: Math.floor(new Date('2026-05-21T10:00:00.000Z').getTime() / 1000),
  coverCachePath: null,
  fingerprint: null,
  note: null,
  category: 'default',
  existsOnDisk: true,
  missingSince: null,
  lastSeenAt: '2026-05-21T10:00:00Z',
  importAt: '2026-05-21T10:00:00Z',
  tags: [],
  openCount: 0,
  ...overrides,
});

const page = (content: Item[], nextAfterId: number | null = null): DirectoryPage => ({
  content, nextAfterId,
});

describe('computeExternalChanges', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('does not treat a plain file without metadata as an external change', () => {
    expect(computeExternalChanges('C:/Library', [fileItem({})], [])).toEqual([]);
  });

  it('detects missing direct children from the database', () => {
    const changes = computeExternalChanges('C:/Library', [], [
      dbItem({ path: 'C:/Library/missing.zip', name: 'missing' }),
      dbItem({ id: 2, path: 'C:/Library/Nested/child.zip', name: 'child' }),
    ]);

    expect(changes).toHaveLength(1);
    expect(changes[0]).toMatchObject({
      kind: 'missing',
      path: 'C:/Library/missing.zip',
      name: 'missing',
    });
  });

  it('detects modified file size or mtime drift', () => {
    const changes = computeExternalChanges('C:/Library', [
      fileItem({ fileSize: 2048 }),
      fileItem({
        path: 'C:/Library/later.zip',
        name: 'later.zip',
        modifiedTime: '2026-05-21T10:05:00.000Z',
      }),
    ], [
      dbItem({ fileSize: 1024 }),
      dbItem({
        id: 2,
        path: 'C:/Library/later.zip',
        name: 'later',
        fileModifiedAt: Math.floor(new Date('2026-05-21T10:00:00.000Z').getTime() / 1000),
      }),
    ]);

    expect(changes.map(change => change.kind)).toEqual(['modified', 'modified']);
  });

  it('normalizes Windows and POSIX path separators before comparing', () => {
    const changes = computeExternalChanges('C:/Library', [
      fileItem({ path: 'C:\\Library\\book.zip' }),
    ], [
      dbItem({ path: 'C:/Library/book.zip' }),
    ]);

    expect(changes).toEqual([]);
  });
});

describe('relocationLabel', () => {
  it.each([
    ['c:\\Library\\new.zip', '重新命名'],
    ['C:/Other/book.zip', '移動'],
    ['D:/Other/new.zip', '移動並重新命名'],
  ])('classifies a new location %s', (target, label) => {
    expect(relocationLabel('C:/Library/book.zip', target)).toBe(label);
  });
});

describe('useExternalChanges', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('loads all DB pages before comparing filesystem changes', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([
      fileItem({ path: 'C:/Library/one.zip', name: 'one.zip' }),
      fileItem({ path: 'C:/Library/two.zip', name: 'two.zip' }),
    ]);
    apiMock.getDirectoryItems
      .mockResolvedValueOnce(page([
        dbItem({ path: 'C:/Library/one.zip', name: 'one' }),
      ], 1))
      .mockResolvedValueOnce(page([
        dbItem({ id: 2, path: 'C:/Library/two.zip', name: 'two' }),
      ]));

    const externalChanges = useExternalChanges(() => 'C:/Library');

    await externalChanges.refresh();

    expect(apiMock.getDirectoryItems).toHaveBeenNthCalledWith(1, 'C:/Library');
    expect(apiMock.getDirectoryItems).toHaveBeenNthCalledWith(2, 'C:/Library', 1);
    expect(externalChanges.changes.value).toEqual([]);
  });

  it('leaves the old record untouched when explicitly treating a candidate as different', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(page([]));
    const dialog = useExternalChanges(() => 'C:/Library');
    await dialog.dismissMove('C:/Library/new.zip');
    expect(apiMock.dismissMove).toHaveBeenCalledExactlyOnceWith('C:/Library/new.zip');
    expect(apiMock.confirmExternalMove).not.toHaveBeenCalled();
    expect(apiMock.removeMissing).not.toHaveBeenCalled();
  });

  it('updates just the requested file and never scans its parent', async () => {
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(page([]));
    const health = useExternalChanges(() => 'C:/Library');
    await health.acceptModification('C:/Library/book.zip');
    expect(apiMock.acceptExternalModification).toHaveBeenCalledWith('C:/Library/book.zip');
    expect(apiMock.removeMissing).not.toHaveBeenCalled();
  });

  it('keeps original records unless the user confirms the selected move', async () => {
    const health = useExternalChanges(() => 'C:/Library');
    const source = { id: 5, path: 'D:/old.zip', verified: false };
    const target = 'C:/Library/book.zip';
    confirm.mockResolvedValueOnce(false);
    await health.confirmMove(source, target);
    expect(confirm.mock.calls[0]?.[0]).toContain('無法驗證內容');
    expect(apiMock.confirmExternalMove).not.toHaveBeenCalled();
    apiMock.listDirFiles.mockResolvedValueOnce([]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(page([]));
    await health.confirmMove({ ...source, id: 8, verified: true }, target);
    expect(apiMock.confirmExternalMove).toHaveBeenCalledWith(8, target);
    expect(apiMock.removeMissing).not.toHaveBeenCalled();
  });

  it('only removes one missing item after explicit confirmation', async () => {
    const health = useExternalChanges(() => 'C:/Library');
    confirm.mockResolvedValueOnce(false);
    await health.removeMissingOne('C:/Library/first.zip');
    expect(apiMock.removeMissing).not.toHaveBeenCalled();
    apiMock.listDirFiles.mockResolvedValueOnce([]).mockResolvedValueOnce([]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(page([]));
    await health.removeMissingOne('C:/Library/second.zip');
    expect(apiMock.removeMissing).toHaveBeenCalledWith('C:/Library/second.zip');
  });

  it('retains a missing record if the file returns before removal', async () => {
    const health = useExternalChanges(() => 'C:/Library');
    apiMock.listDirFiles.mockResolvedValueOnce([fileItem({})]).mockResolvedValueOnce([fileItem({})]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(page([dbItem({})]));
    await health.removeMissingOne('c:\\Library\\book.zip');
    expect(apiMock.removeMissing).not.toHaveBeenCalled();
  });

  it('shows a move candidate once and waits for the user', async () => {
    const health = useExternalChanges(() => 'C:/Library');
    const path = 'C:/Library/another.zip';
    const originals = [{ id: 1, path: 'C:/Library/book.zip', verified: true }];
    apiMock.listDirFiles.mockResolvedValueOnce([fileItem({ path })]);
    apiMock.getDirectoryItems.mockResolvedValueOnce(page([dbItem({}), dbItem({ id: 2, path, originals })]));
    await health.refresh();
    expect(health.changes.value).toMatchObject([{ kind: 'relocated', path, originals }]);
    expect(apiMock.confirmExternalMove).not.toHaveBeenCalled();
    expect(apiMock.removeMissing).not.toHaveBeenCalled();
  });

  it('invalidates pending confirmation when the health view closes', async () => {
    const scope = effectScope();
    const health = scope.run(() => useExternalChanges(() => 'C:/Library'))!;
    const pending = health.removeMissingOne('C:/Library/book.zip');
    scope.stop();
    await pending;
    expect(apiMock.removeMissing).not.toHaveBeenCalled();
    expect(apiMock.listDirFiles).not.toHaveBeenCalled();
  });

  it('keeps newer source refresh results when an older refresh resolves later', async () => {
    let currentPath = 'C:/Old';
    let resolveOldFiles!: (items: FileItem[]) => void;
    let resolveOldDb!: (result: DirectoryPage) => void;
    let resolveNewFiles!: (items: FileItem[]) => void;
    let resolveNewDb!: (result: DirectoryPage) => void;
    const oldFiles = new Promise<FileItem[]>(resolve => { resolveOldFiles = resolve; });
    const oldDb = new Promise<DirectoryPage>(resolve => { resolveOldDb = resolve; });
    const newFiles = new Promise<FileItem[]>(resolve => { resolveNewFiles = resolve; });
    const newDb = new Promise<DirectoryPage>(resolve => { resolveNewDb = resolve; });
    apiMock.listDirFiles.mockImplementation(path => path === 'C:/Old' ? oldFiles : newFiles);
    apiMock.getDirectoryItems.mockImplementation(path => (
      path === 'C:/Old' ? oldDb : newDb
    ));

    const externalChanges = useExternalChanges(() => currentPath);
    const oldRefresh = externalChanges.refresh();
    currentPath = 'C:/New';
    const newRefresh = externalChanges.refresh();

    resolveNewFiles([]);
    resolveNewDb(page([dbItem({ path: 'C:/New/new.zip', name: 'new.zip' })]));
    await newRefresh;
    expect(externalChanges.changes.value[0]?.path).toBe('C:/New/new.zip');

    resolveOldFiles([fileItem({ path: 'C:/Old/old.zip', name: 'old.zip' })]);
    resolveOldDb(page([]));
    await oldRefresh;
    expect(externalChanges.changes.value[0]?.path).toBe('C:/New/new.zip');
  });
});
