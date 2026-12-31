import { describe, expect, it, vi, beforeEach } from 'vitest';
import type { FileItem, Item } from '../api';
import { api } from '../api';
import { nativeImage } from '../platform';
import { readPanePreview } from './ExplorerInfoPane.vue';

vi.mock('../platform', () => ({ nativeImage: vi.fn(async () => 'shell') }));
vi.mock('../api', () => ({ api: {
  getImageBase64ByPath: vi.fn(async () => 'photo'),
  getArchiveImageBase64ByPath: vi.fn(async () => 'custom'),
  getZipCoverByPath: vi.fn(async () => 'cover'),
} }));
const file = (extension: string): FileItem => ({
  path: 'C:/mock/test.' + extension, name: 'test.' + extension, extension,
  fileSize: 0, isDir: false, modifiedTime: null,
});

describe('檔案資訊窗格唯讀預覽', () => {
  beforeEach(() => vi.clearAllMocks());
  it('搜尋中直接讀照片及壓縮檔，優先使用指定封面', async () => {
    expect(await readPanePreview(file('PNG'), undefined, true)).toBe('photo');
    expect(await readPanePreview(file('zip'), undefined, true)).toBe('cover');
    const cover = { coverCachePath: '3.jpg' } as Item;
    expect(await readPanePreview(file('cbz'), cover, true)).toBe('custom');
    expect(api.getArchiveImageBase64ByPath).toHaveBeenCalledWith('C:/mock/test.cbz', '3.jpg');
    expect(nativeImage).not.toHaveBeenCalled();
  });
  it('搜尋、下載中、離線和資料夾都不產生 Shell 預覽', async () => {
    expect(await readPanePreview(file('pdf'), undefined, true)).toBe('');
    expect(await readPanePreview({ ...file('png'), settling: true }, undefined, false)).toBe('');
    expect(await readPanePreview(file('png'), { existsOnDisk: false } as Item, false)).toBe('');
    expect(await readPanePreview({ ...file('png'), isDir: true }, undefined, false)).toBe('');
    expect(api.getImageBase64ByPath).not.toHaveBeenCalled();
    expect(nativeImage).not.toHaveBeenCalled();
    expect(await readPanePreview(file('pdf'), undefined, false)).toBe('shell');
  });
});
