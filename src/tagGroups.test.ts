import { describe, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { addConditions, draggedTags, dropTags, groupTree, selectTags, startTagDrag, tagDropLabel, type TagFolder } from './tagGroups';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('./composables/useTagShortcuts', () => ({ useTagShortcuts: () => ({ rememberTag: vi.fn() }) }));
vi.mock('./composables/useToast', () => ({ useToast: () => ({ show: vi.fn() }) }));

describe('標籤管理', () => {
  it('Ctrl、Shift 選取與搜尋條件互相獨立，加入條件不反轉已有選項', () => {
    const order = [3, 2, 1, 4];
    const filter = { all: [1], any: [2], exclude: [3, 4] };
    const range = selectTags(order, [3], 1, 3, false, true);
    expect(range).toEqual([3, 2, 1]);
    expect(selectTags(order, range, 2, 3, true, false)).toEqual([3, 1]);
    expect(addConditions(filter, 'all', range)).toEqual({ all: [3, 2, 1], any: [], exclude: [4] });
    expect(filter).toEqual({ all: [1], any: [2], exclude: [3, 4] });
  });
  it('同一個標籤可出現在不同層，搜尋可檢視摺疊中的子組', () => {
    const groups: TagFolder[] = Array.from({ length: 500 }, (_, i) => ({
      id: i + 1, parentId: i ? 1 : null, expanded: false, name: '分類' + i, tagIds: [3, 4],
    }));
    expect(groupTree(groups)).toHaveLength(1);
    const all = groupTree(groups, true);
    expect(all).toHaveLength(500);
    expect(all[499]).toMatchObject({ path: '分類0 › 分類499', depth: 1, tagIds: [3, 4] });
  });
  it('批次拖放以單一操作提交，忽略重複的路徑及標籤', async () => {
    const data = new Map<string, string>();
    const event = {
      preventDefault: vi.fn(), stopPropagation: vi.fn(),
      dataTransfer: { get types() { return [...data.keys()]; },
        getData: (key: string) => data.get(key), setData: (key: string, value: string) => data.set(key, value) },
    } as unknown as DragEvent;
    const files = ['A', 'B', 'C'];
    expect(await dropTags(event, files)).toBe(false);
    startTagDrag(event, [1, 2, 3]);
    expect(tagDropLabel(files, event)).toBe('3 個標籤 → 3 個項目');
    vi.mocked(invoke).mockResolvedValueOnce({ updated: files, failures: [], skipped: 0 });
    expect(await dropTags(event, [...files, 'A'])).toBe(true);
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith('apply_tags_by_path', { paths: files, tagIds: [1, 2, 3], mode: 'add', name: undefined });
    data.set('application/x-ctp-tags', '[1,1,2]');
    expect(draggedTags(event)).toEqual([1, 2]);
    data.set('application/x-ctp-tags', '[null]');
    expect(draggedTags(event)).toEqual([]);
  });
});
