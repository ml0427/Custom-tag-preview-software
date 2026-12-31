import { computed, ref } from 'vue';
import { describe, expect, it } from 'vitest';
import { useGallerySelection } from './useGallerySelection';
import type { FileItem, Item } from '../api';

const file = (index: number): FileItem => ({
  name: `item-${index}.zip`,
  path: `C:/Library/item-${index}.zip`,
  isDir: false,
  fileSize: index,
  modifiedTime: '2026-05-21 10:00',
  extension: 'zip',
});

const item = (path: string): Item => ({
  id: 1,
  path,
  itemType: 'file',
  name: path,
  fileSize: 1,
  fileModifiedAt: null,
  coverCachePath: null,
  fingerprint: null,
  category: 'default',
  existsOnDisk: true,
  missingSince: null,
  lastSeenAt: '2026-05-21T10:00:00Z',
  openCount: 0,
  importAt: '2026-05-21T10:00:00Z',
  tags: [],
});

const mouse = (options: Partial<MouseEvent>) => options as MouseEvent;

describe('useGallerySelection', () => {
  it('drops a moved selection after refreshing the source, including an empty directory', () => {
    const shown = ref([file(1), file(2)]);
    const selection = useGallerySelection(computed(() => shown.value), computed(() => new Map()));
    selection.retainSelection(shown.value.map(entry => entry.path));
    shown.value = [file(1)];
    selection.reconcileDirectory(shown.value);
    expect(selection.selectedPaths.value).toEqual([file(1).path]);
    expect(selection.selectedFileItemPath.value).toBe(file(1).path);
    expect(selection.hiddenCount.value).toBe(0);
    shown.value = [];
    selection.reconcileDirectory([]);
    expect(selection.selectedPaths.value).toEqual([]);
    expect(selection.selectedFileItemPath.value).toBeNull();
    expect(selection.hiddenCount.value).toBe(0);
  });

  it('keeps filtered files, including a copy source, while discarding only missing paths', () => {
    const selection = useGallerySelection(computed(() => [file(1)]), computed(() => new Map()));
    selection.retainSelection([file(1).path, file(2).path, file(3).path]);
    selection.reconcileDirectory([file(1), file(2)]);
    expect(selection.selectedPaths.value).toEqual([file(1).path, file(2).path]);
    expect(selection.hiddenCount.value).toBe(1);
  });

  it('keeps the focus within the checked set and clears the final Ctrl click', () => {
    const files = [file(1), file(2), file(3)];
    const selection = useGallerySelection(computed(() => files), computed(() => new Map()));
    for (const entry of files) selection.handleFileItemClick(entry, mouse({ ctrlKey: true }));
    selection.handleFileItemClick(files[2], mouse({ ctrlKey: true }));
    expect(selection.selectedPaths.value).toEqual(files.slice(0, 2).map(entry => entry.path));
    expect(selection.selectedFileItemPath.value).toBe(files[1].path);
    selection.handleFileItemClick(files[0], mouse({ metaKey: true }));
    expect(selection.selectedFileItemPath.value).toBe(files[1].path);
    selection.handleFileItemClick(files[1], mouse({ ctrlKey: true }));
    expect(selection.selectedPaths.value).toEqual([]);
    expect(selection.selectedFileItemPath.value).toBeNull();
  });

  it('preserves hidden choices without offering their metadata for bulk operations', () => {
    const files = [file(1), file(2), file(3)];
    const shown = ref(files);
    const db = new Map(files.map(f => [f.path.toLowerCase().replace(/\//g, '\\'), item(f.path)]));
    const selection = useGallerySelection(computed(() => shown.value), computed(() => db));
    selection.handleFileItemClick(files[0]);
    selection.handleFileItemClick(files[2], mouse({ shiftKey: true }));
    shown.value = [files[1]];
    expect(selection.hiddenCount.value).toBe(2);
    expect(selection.selectedItem.value).toBeNull();
    expect(selection.selectedItemsData.value).toEqual([item(files[1].path)]);
    selection.keepVisible();
    expect(selection.selectedPaths.value).toEqual([files[1].path]);
    expect(selection.selectedFileItemPath.value).toBe(files[1].path);
    shown.value = [];
    selection.keepVisible();
    expect(selection.selectedFileItemPath.value).toBeNull();
  });

  it('recomputes the range after sorting and replaces selection on programmatic navigation', () => {
    const files = [file(1), file(2), file(3)];
    const shown = ref(files);
    const selection = useGallerySelection(computed(() => shown.value), computed(() => new Map()));
    selection.handleFileItemClick(files[0]);
    shown.value = [...files].reverse();
    selection.handleFileItemClick(files[1], mouse({ shiftKey: true }));
    expect(selection.selectedPaths.value).toEqual([files[1].path, files[0].path]);
    selection.selectPath(files[2].path);
    expect(selection.selectedPaths.value).toEqual([files[2].path]);
    selection.clearSelection();
    expect(selection.selectedPaths.value).toEqual([]);
  });

  it('replaces the shift range from the anchor instead of accumulating old ranges', () => {
    const files = ref(Array.from({ length: 15 }, (_, index) => file(index + 1)));
    const itemByPath = computed(() => new Map(files.value.map(file => [file.path.toLowerCase().replace(/\//g, '\\'), item(file.path)])));
    const selection = useGallerySelection(computed(() => files.value), itemByPath);

    selection.handleFileItemClick(files.value[4]);
    selection.handleFileItemClick(files.value[14], mouse({ shiftKey: true }));
    selection.handleFileItemClick(files.value[9], mouse({ shiftKey: true }));

    expect(selection.selectedPaths.value).toEqual(files.value.slice(4, 10).map(file => file.path));
  });
});
