import { ref, type Ref } from 'vue';
import type { Item, Tag } from '../api';
import { validTagIds } from '../utils/galleryFilters';
import { useToast } from './useToast';

import { preferenceKey } from '../utils/tagPreferences';
const PINNED = preferenceKey('gallery:pinned-tags');
const RECENT = preferenceKey('gallery:recent-tags');
const pinned = ref<number[]>([]);
const recent = ref<number[]>([]);
let loaded = false;

function readIds(key: string) {
  try {
    const ids: unknown = JSON.parse(localStorage.getItem(key) ?? '[]');
    return validTagIds(ids) ? [...new Set(ids)] : [];
  } catch {
    return [];
  }
}

export function useTagShortcuts() {
  if (!loaded) {
    pinned.value = readIds(PINNED);
    recent.value = readIds(RECENT);
    if (typeof window !== 'undefined') {
      window.addEventListener('storage', event => {
        if (event.key === PINNED) pinned.value = readIds(PINNED);
        if (event.key === RECENT) recent.value = readIds(RECENT);
      });
    }
    loaded = true;
  }

  function save(key: string, target: Ref<number[]>, next: number[]) {
    target.value = next;
    try {
      localStorage.setItem(key, JSON.stringify(next));
    } catch {
      useToast().show('無法儲存標籤偏好，僅在本次使用中生效。', 'error');
    }
  }

  function togglePin(id: number) {
    const ids = pinned.value;
    save(PINNED, pinned, ids.includes(id) ? ids.filter(value => value !== id) : [id, ...ids]);
  }

  function rememberTag(id: number) {
    save(RECENT, recent, [id, ...recent.value.filter(value => value !== id)].slice(0, 10));
  }

  return { pinned, recent, togglePin, rememberTag };
}

export function selectionTagCounts(items: Item[]) {
  const counts = new Map<number, number>();
  for (const item of items) {
    for (const tag of item.tags) counts.set(tag.id, (counts.get(tag.id) ?? 0) + 1);
  }
  return counts;
}

export function groupQuickTags(
  tags: Tag[], counts: Map<number, number>, total: number,
  pinnedIds: number[], recentIds: number[], search: string,
) {
  const term = search.trim().toLowerCase();
  const groups: { label: string; tags: Tag[] }[] = [];
  const remaining = new Map(tags.map(tag => [tag.id, tag]));
  const collect = (label: string, ids: number[]) => {
    const group: Tag[] = [];
    for (const id of ids) {
      const tag = remaining.get(id);
      if (!tag) continue;
      group.push(tag);
      remaining.delete(id);
    }
    if (group.length) groups.push({ label, tags: group });
  };
  if (!term) {
    const ids = [...counts.keys()];
    collect(total > 1 ? '共同標籤' : '已有標籤', ids.filter(id => counts.get(id) === total));
    collect('部分項目已有', ids.filter(id => counts.get(id) !== total));
    collect('已釘選', pinnedIds);
    collect('最近使用', recentIds);
  }
  const matches = [...remaining.values()].filter(tag => tag.name.toLowerCase().includes(term));
  const exact = term ? matches.find(tag => tag.name.toLowerCase() === term) : undefined;
  if (exact) matches.unshift(...matches.splice(matches.indexOf(exact), 1));
  const label = term ? '搜尋結果' : '其他標籤';
  if (matches.length) groups.push({ label: matches.length > 50 ? label + '（前 50 筆）' : label, tags: matches.slice(0, 50) });
  return { groups, exact };
}
