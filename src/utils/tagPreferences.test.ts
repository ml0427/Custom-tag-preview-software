import { describe, expect, it } from 'vitest';
import { migrateTagPreferences, preferenceKey } from './tagPreferences';
import { readSavedFilters } from './galleryFilters';

const pins = 'gallery:pinned-tags';
const filters = 'gallery:tags:saved-filters';
function storageWithLegacyData() {
  const data = new Map([
    [pins, '[3, 8]'],
    [filters, JSON.stringify([{
      name: '收藏', search: '', frequent: false, tags: { all: [3], any: [], exclude: [8] },
    }])],
  ]);
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => data.set(key, value),
    get length() { return data.size; },
    key: (i: number) => Array.from(data.keys())[i] ?? null,
    removeItem: (key: string) => data.delete(key),
    clear: () => data.clear(),
  } satisfies Storage;
}
const tags = [{ id: 3, name: '待整理' }, { id: 8, name: '收藏' }];
describe('WebView preferences for a standalone migration', () => {
  it('does not equate the old and new numbers when no name mapping exists', () => {
    const store = storageWithLegacyData();
    migrateTagPreferences(store, {}, tags);
    expect(store.getItem(preferenceKey(pins))).toBeNull();
    expect(store.getItem(preferenceKey(filters))).toBeNull();
    expect(store.getItem(pins)).toBe('[3, 8]');
  });

  it('uses names to translate IDs exactly once, including exclusion groups', () => {
    const store = storageWithLegacyData();
    const mapping = { 3: '收藏', 8: '待整理' };
    migrateTagPreferences(store, mapping, tags);
    expect(store.getItem(preferenceKey(pins))).toBe('[8,3]');
    expect(readSavedFilters(store.getItem(preferenceKey(filters)))[0]?.tags).toEqual({ all: [8], any: [], exclude: [3] });
    store.setItem(preferenceKey(pins), '[]');
    migrateTagPreferences(store, mapping, tags);
    expect(store.getItem(preferenceKey(pins))).toBe('[]');
  });

  it('keeps a partially mapped filter unavailable until all its conditions can be restored', () => {
    const store = storageWithLegacyData();
    migrateTagPreferences(store, { 3: '收藏' }, tags);
    expect(store.getItem(preferenceKey(filters))).toBe('[]');
    store.setItem(preferenceKey(pins), '[]');
    migrateTagPreferences(store, { 3: '收藏', 8: '待整理' }, tags);
    expect(store.getItem(preferenceKey(pins))).toBe('[3]');
    expect(readSavedFilters(store.getItem(preferenceKey(filters)))).toHaveLength(1);
  });
});
