import type { Tag } from '../api';

export const tagGroups = { all: '包含全部', any: '包含任一', exclude: '排除' } as const;
export type TagGroup = keyof typeof tagGroups;
export type TagFilter = Record<TagGroup, number[]>;
export const groupKeys = Object.keys(tagGroups) as TagGroup[];
export const emptyFilter = (): TagFilter => ({ all: [], any: [], exclude: [] });
export const singleTag = (id: number): TagFilter => ({ ...emptyFilter(), all: [id] });
export const filterIds = (filter: TagFilter) => groupKeys.flatMap(key => filter[key]);
export const filterKey = (filter: TagFilter) => JSON.stringify(groupKeys.map(key => [...filter[key]].sort((a, b) => a - b)));

export function toggleFilterTag(filter: TagFilter, group: TagGroup, id: number): TagFilter {
  const next = emptyFilter();
  for (const key of groupKeys) next[key] = filter[key].filter(value => value !== id);
  if (!filter[group].includes(id)) next[group].push(id);
  return next;
}

export function retainTags(filter: TagFilter, tags: Tag[]): TagFilter {
  const valid = new Set(tags.map(tag => tag.id));
  const next = emptyFilter();
  for (const key of groupKeys) next[key] = filter[key].filter(id => valid.has(id));
  return next;
}

export interface GalleryFilter {
  tags: TagFilter;
  search: string;
  frequent: boolean;
}
export interface SavedFilter extends GalleryFilter { name: string }

export function validTagIds(ids: unknown): ids is number[] {
  return Array.isArray(ids) && ids.every(id => Number.isSafeInteger(id) && id > 0);
}

export function readSavedFilters(raw: string | null): SavedFilter[] {
  try {
    const entries: unknown = JSON.parse(raw ?? '[]');
    if (!Array.isArray(entries)) return [];
    return entries.filter(entry =>
      typeof entry?.name === 'string' && entry.name.trim() &&
      typeof entry.search === 'string' && typeof entry.frequent === 'boolean' &&
      groupKeys.every(key => validTagIds(entry.tags?.[key])) &&
      new Set(filterIds(entry.tags)).size === filterIds(entry.tags).length
    );
  } catch {
    return [];
  }
}
