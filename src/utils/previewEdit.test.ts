import { describe, expect, it } from 'vitest';
import type { Item } from '../api';
import { getPreviewEditCapabilities } from './previewEdit';

const item = (overrides: Partial<Item>): Item => ({
  id: 1,
  path: 'C:/Library/book.zip',
  itemType: 'file',
  name: 'book.zip',
  fileSize: 100,
  fileModifiedAt: 1_779_340_800,
  coverCachePath: null,
  fingerprint: null,
  category: 'comic',
  existsOnDisk: true,
  missingSince: null,
  lastSeenAt: '2026-05-28T10:00:00Z',
  openCount: 0,
  importAt: '2026-05-28T10:00:00Z',
  tags: [],
  ...overrides,
});

describe('getPreviewEditCapabilities', () => {
  it('enables file tags and ZIP cover editing without folder-only automation', () => {
    expect(getPreviewEditCapabilities(item({ itemType: 'file' }), 'full')).toEqual({
      canEditName: true,
      canEditTags: true,
      canEditCategory: false,
      canEditFolderRules: false,
      canEditCoverImages: true,
    });
  });

  it('enables folder tags and automation fields without file-only category or cover images', () => {
    expect(getPreviewEditCapabilities(item({
      itemType: 'folder',
      path: 'C:/Library/Series',
      name: 'Series',
      fileSize: null,
      category: null,
    }), 'full')).toEqual({
      canEditName: true,
      canEditTags: true,
      canEditCategory: false,
      canEditFolderRules: true,
      canEditCoverImages: false,
    });
  });

  it('keeps folder rules independent of tags and limits cover editing to thumbnails', () => {
    expect(getPreviewEditCapabilities(item({ itemType: 'folder' }), 'tags')).toMatchObject({
      canEditName: true, canEditTags: true, canEditFolderRules: true, canEditCoverImages: false,
    });
    expect(getPreviewEditCapabilities(item({ path: 'C:/Library/圖片.CbZ' }), 'tags')).toMatchObject({
      canEditCoverImages: false, canEditTags: true,
    });
    expect(getPreviewEditCapabilities(item({}), 'thumbs')).toMatchObject({
      canEditCoverImages: true, canEditTags: false,
    });
  });

  it.each(['png', 'rar', 'zip.bak', 'pdf', '7z'])('hides cover editing on %s', extension => {
    expect(getPreviewEditCapabilities(item({ path: 'C:/Library/book.' + extension }), 'full').canEditCoverImages).toBe(false);
  });

  it('keeps rename available in browse mode and does not expose metadata editing until permissions are known', () => {
    const readOnly = {
      canEditName: true, canEditTags: false, canEditCategory: false,
      canEditFolderRules: false, canEditCoverImages: false,
    };
    expect(getPreviewEditCapabilities(item({}))).toEqual(readOnly);
    expect(getPreviewEditCapabilities(item({ itemType: 'folder' }), 'browse')).toEqual({ ...readOnly, canEditFolderRules: true });
    expect(getPreviewEditCapabilities(item({ existsOnDisk: false }), 'full')).toEqual({ ...readOnly, canEditName: false });
  });
});
