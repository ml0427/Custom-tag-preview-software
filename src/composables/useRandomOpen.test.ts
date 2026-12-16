import { afterEach, describe, expect, it, vi } from 'vitest';
import { nextTick, ref } from 'vue';
import type { FileItem } from '../api';
import { useRandomFolderReturn, useRandomOpen } from './useRandomOpen';

const file = { name: 'book.zip', path: 'C:/Library/book.zip', isDir: false } as FileItem;
const folder = { name: 'Series', path: 'C:/Library/Series', isDir: true } as FileItem;

describe('random folder return', () => {
  it('restores nested picks only once, matching drive roots and path separators', async () => {
    const source = ref<string | null>('C:/');
    const { navigateDirectory, returningFolder } = useRandomFolderReturn(source);
    navigateDirectory('C:/Library', true);
    await nextTick();
    navigateDirectory(folder.path, true);
    await nextTick();
    expect(returningFolder.value).toBeNull();
    navigateDirectory('c:\\Library\\');
    await nextTick();
    expect(returningFolder.value).toBe(folder.path);
    navigateDirectory('C:\\');
    await nextTick();
    expect(returningFolder.value).toBe('c:\\Library\\');
    navigateDirectory('C:/Library');
    await nextTick();
    navigateDirectory('C:/');
    await nextTick();
    expect(returningFolder.value).toBeNull();
  });

  it('forgets the pick after switching to another branch, even with a shared prefix', async () => {
    const source = ref<string | null>('C:/Library');
    const { navigateDirectory, returningFolder } = useRandomFolderReturn(source);
    navigateDirectory(folder.path, true);
    await nextTick();
    source.value = 'C:/Library/Series2';
    await nextTick();
    source.value = folder.path;
    await nextTick();
    navigateDirectory('C:/Library');
    await nextTick();
    expect(returningFolder.value).toBeNull();
  });
});

describe('useRandomOpen', () => {
  afterEach(() => vi.restoreAllMocks());

  it.each([0, 0.999999])('can open either a file or a folder from the displayed items (%s)', async random => {
    vi.spyOn(Math, 'random').mockReturnValue(random);
    const openItem = vi.fn();
    const { openRandomItem } = useRandomOpen({
      getItems: () => [file, folder],
      openItem,
      showToast: vi.fn(),
    });

    await openRandomItem();

    expect(openItem).toHaveBeenCalledExactlyOnceWith(random === 0 ? file : folder);
  });

  it('uses the latest filtered results on every request', async () => {
    let displayed = [file];
    const openItem = vi.fn();
    const { openRandomItem } = useRandomOpen({
      getItems: () => displayed,
      openItem,
      showToast: vi.fn(),
    });

    await openRandomItem();
    displayed = [folder];
    await openRandomItem();

    expect(openItem).toHaveBeenNthCalledWith(1, file);
    expect(openItem).toHaveBeenNthCalledWith(2, folder);
  });

  it('reports an empty view without opening anything', async () => {
    const openItem = vi.fn();
    const showToast = vi.fn();
    const { openRandomItem, isRandomOpening } = useRandomOpen({
      getItems: () => [], openItem, showToast,
    });

    await openRandomItem();

    expect(openItem).not.toHaveBeenCalled();
    expect(showToast).toHaveBeenCalledWith('目前沒有可隨機開啟的項目', 'info');
    expect(isRandomOpening.value).toBe(false);
  });

  it('ignores repeat requests while an item is still opening', async () => {
    let finish!: () => void;
    const openItem = vi.fn(() => new Promise<void>(resolve => { finish = resolve; }));
    const { openRandomItem, isRandomOpening } = useRandomOpen({
      getItems: () => [file], openItem, showToast: vi.fn(),
    });

    const pending = openRandomItem();
    expect(isRandomOpening.value).toBe(true);
    await openRandomItem();
    expect(openItem).toHaveBeenCalledOnce();
    finish();
    await pending;
    expect(isRandomOpening.value).toBe(false);
  });

  it('reports open failures and allows another attempt', async () => {
    const openItem = vi.fn().mockRejectedValueOnce(new Error('missing')).mockResolvedValueOnce(undefined);
    const showToast = vi.fn();
    const { openRandomItem, isRandomOpening } = useRandomOpen({
      getItems: () => [folder], openItem, showToast,
    });

    await openRandomItem();
    expect(showToast).toHaveBeenCalledWith('隨機開啟失敗：Error: missing', 'error');
    expect(isRandomOpening.value).toBe(false);
    await openRandomItem();
    expect(openItem).toHaveBeenCalledTimes(2);
  });
});
