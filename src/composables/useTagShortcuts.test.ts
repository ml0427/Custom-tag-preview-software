import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Item } from '../api';
import { groupQuickTags, selectionTagCounts, useTagShortcuts } from './useTagShortcuts';

const tags = Array.from({ length: 70 }, (_, index) => ({ id: index + 1, name: 'tag' + (index + 1) }));

describe('quick tags', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('shows shared and partial tags once, including pinned and recently used tags', () => {
    const counts = selectionTagCounts([{ tags: tags.slice(0, 2) }, { tags: [tags[0]] }] as Item[]);
    const { groups } = groupQuickTags(tags, counts, 2, [1, 3, 999], [3, 4, 2], '');
    expect(counts.get(1)).toBe(2);
    expect(counts.get(2)).toBe(1);
    expect(groups.slice(0, 4).map(group => group.tags.map(tag => tag.id))).toEqual([[1], [2], [3], [4]]);
    expect(groups[4].tags).toHaveLength(50);
    expect(groups[4].tags[0].id).toBe(5);
  });

  it('includes untracked items in the selection total and prioritizes exact matches', () => {
    const counts = new Map([[2, 1]]);
    expect(groupQuickTags(tags, counts, 2, [], [], '').groups[0].label).toBe('部分項目已有');
    const result = groupQuickTags([...tags, { id: 71, name: 'Tag' }], counts, 2, [], [], ' TAG ');
    expect(result.exact?.id).toBe(71);
    expect(result.groups[0].tags[0].id).toBe(71);
    expect(groupQuickTags(tags, counts, 2, [], [], 'unique').groups).toEqual([]);
  });

  it('persists pins across panels and deduplicates recent tags', () => {
    const storage = new Map([['ctp:v2:gallery:pinned-tags', '[1,2]'], ['ctp:v2:gallery:recent-tags', 'invalid']]);
    vi.stubGlobal('localStorage', { getItem: (k: string) => storage.get(k), setItem: (k: string, v: string) => storage.set(k, v) });
    const shortcuts = useTagShortcuts();
    shortcuts.togglePin(1);
    shortcuts.togglePin(3);
    for (let i = 1; i <= 12; i++) shortcuts.rememberTag(i);
    shortcuts.rememberTag(7);
    expect(useTagShortcuts().pinned.value).toEqual([3, 2]);
    expect(storage.get('ctp:v2:gallery:pinned-tags')).toBe('[3,2]');
    expect(JSON.parse(storage.get('ctp:v2:gallery:recent-tags')!)).toEqual([7, 12, 11, 10, 9, 8, 6, 5, 4, 3]);
  });
});
