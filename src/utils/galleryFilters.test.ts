import { describe, expect, it } from 'vitest';
import { emptyFilter, filterKey, readSavedFilters, retainTags, singleTag, toggleFilterTag } from './galleryFilters';

describe('gallery tag conditions', () => {
  it('moves a tag between groups without contradictory conditions and removes it on a second click', () => {
    const initial = singleTag(7);
    const withAny = toggleFilterTag(initial, 'any', 2);
    const next = toggleFilterTag(withAny, 'exclude', 7);
    expect(next).toEqual({ all: [], any: [2], exclude: [7] });
    expect(toggleFilterTag(next, 'exclude', 7)).toEqual({ all: [], any: [2], exclude: [] });
    expect(initial).toEqual({ all: [7], any: [], exclude: [] });
  });

  it('shares scroll memory only for equivalent group membership', () => {
    const first = { all: [8, 1], any: [2], exclude: [3] };
    expect(filterKey(first)).toBe(filterKey({ ...first, all: [1, 8] }));
    expect(filterKey(first)).not.toBe(filterKey({ ...first, any: [3], exclude: [2] }));
    expect(first.all).toEqual([8, 1]);
  });

  it('removes deleted tags from the active view while preserving the stored condition', () => {
    const filter = { all: [8], any: [2], exclude: [3] };
    const tags = [{ id: 8, name: 'renamed' }, { id: 3, name: 'other' }];
    expect(retainTags(filter, tags)).toEqual({ all: [8], any: [], exclude: [3] });
    expect(filter.any).toEqual([2]);
  });

  it('round-trips combined presets and rejects corrupt or conflicting storage', () => {
    const preset = { name: '旅行', search: '海', frequent: true, tags: { all: [8], any: [3, 4], exclude: [2] } };
    const invalid = [
      null, { ...preset, tags: { ...emptyFilter(), any: [null] } },
      { ...preset, tags: { ...preset.tags, all: [2] } },
      { ...preset, tags: null }, { ...preset, frequent: 'yes' },
    ];
    expect(readSavedFilters(JSON.stringify([...invalid, preset]))).toEqual([preset]);
    expect(readSavedFilters('{')).toEqual([]);
    expect(readSavedFilters(null)).toEqual([]);
  });
});
