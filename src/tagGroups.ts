import { invoke } from '@tauri-apps/api/core';
import { api, type Tag } from './api';
import { useTagShortcuts } from './composables/useTagShortcuts';
import { useToast } from './composables/useToast';
import { readSavedFilters, validTagIds, type SavedFilter, type TagFilter, type TagGroup, groupKeys, emptyFilter } from './utils/galleryFilters';
import { preferenceKey } from './utils/tagPreferences';

export interface TagFolder {
  id: number;
  parentId: number | null;
  name: string;
  expanded: boolean;
  tagIds: number[];
}

export interface TagBatchReport {
  updated: string[];
  failures: string[];
  skipped: number;
}

export type GroupChange =
  | { action: 'create'; name: string; parentId: number | null }
  | { action: 'createTag' | 'rename'; name: string; id: number }
  | { action: 'delete'; id: number }
  | { action: 'expand'; id: number; expanded: boolean }
  | { action: 'move'; id: number; parentId: number | null; before?: number }
  | { action: 'members'; id: number; tagIds: number[]; add: boolean };

export const getTagGroups = () => invoke<TagFolder[]>('get_tag_groups');
export const changeTagGroup = (input: GroupChange) => invoke<TagFolder[]>('change_tag_group', { input });
export const deleteTagsGlobal = (tagIds: number[]) => invoke<TagBatchReport>('delete_tags_global', { tagIds });
export const savedKey = preferenceKey('gallery:tags:saved-filters');
export const savedTagFilters = (): SavedFilter[] => readSavedFilters(localStorage.getItem(savedKey));

export async function tagMenuData() {
  const [groups, tags] = await Promise.all([getTagGroups(), api.getTags()]);
  const { pinned, recent } = useTagShortcuts();
  const byId = new Map(tags.map(tag => [tag.id, tag]));
  const frequent = [...new Set([...pinned.value, ...recent.value])].map(id => byId.get(id)).filter((t): t is Tag => !!t);
  return { groups, frequent, tags };
}

export async function applyTags(paths: string[], tagIds: number[], mode: 'add' | 'remove' | 'clear' = 'add', name?: string) {
  const report = await invoke<TagBatchReport>('apply_tags_by_path', {
    paths: [...new Set(paths)], tagIds: [...new Set(tagIds)], mode, name,
  });
  const { show } = useToast();
  if (report.failures.length) {
    show('已更新 ' + report.updated.length + ' 項，失敗 ' + report.failures.length + ' 項\n' + report.failures.join('\n'), 'error', 10000);
  } else {
    show('已更新 ' + report.updated.length + ' 項' + (report.skipped ? '，' + report.skipped + ' 項無變動' : ''), 'success');
  }
  if (mode === 'add' && report.updated.length) {
    const { rememberTag } = useTagShortcuts();
    for (const id of tagIds) rememberTag(id);
  }
  return report;
}

export function selectTags(order: number[], previous: number[], id: number, anchor: number | undefined, ctrl: boolean, shift: boolean) {
  const a = anchor === undefined ? -1 : order.indexOf(anchor);
  const b = order.indexOf(id);
  if (shift && a >= 0 && b >= 0) {
    const range = order.slice(Math.min(a, b), Math.max(a, b) + 1);
    return [...new Set(ctrl ? [...previous, ...range] : range)];
  }
  if (!ctrl) return [id];
  return previous.includes(id) ? previous.filter(value => value !== id) : [...previous, id];
}

export function addConditions(filter: TagFilter, group: TagGroup, ids: number[]) {
  const next = emptyFilter();
  const set = new Set(ids);
  for (const key of groupKeys) next[key] = filter[key].filter(id => !set.has(id));
  next[group].push(...set);
  return next;
}

export function groupTree(groups: TagFolder[], showAll = false) {
  const children = new Map<number | null, TagFolder[]>();
  for (const group of groups) {
    if (!children.has(group.parentId)) children.set(group.parentId, []);
    children.get(group.parentId)!.push(group);
  }
  const visible: (TagFolder & { depth: number; path: string })[] = [];
  const visited = new Set<number>();
  function visit(parentId: number | null, depth: number, prefix: string) {
    for (const group of children.get(parentId) ?? []) {
      if (visited.has(group.id)) continue;
      visited.add(group.id);
      const path = prefix + group.name;
      visible.push({ ...group, depth, path });
      if (showAll || group.expanded) visit(group.id, depth + 1, path + ' › ');
    }
  }
  visit(null, 0, '');
  return visible;
}

const dragType = 'application/x-ctp-tags';
export function startTagDrag(event: DragEvent, ids: number[]) {
  const data = event.dataTransfer;
  if (!data || !ids.length) return;
  data.effectAllowed = 'copy';
  data.setData(dragType, JSON.stringify(ids));
  data.setData('application/x-ctp-tag-count-' + ids.length, String(ids.length));
}
export function hasTagDrag(event: DragEvent) {
  return !!event.dataTransfer?.types.includes(dragType);
}
export function draggedTags(event: DragEvent): number[] {
  try {
    const ids: unknown = JSON.parse(event.dataTransfer?.getData(dragType) ?? '');
    return validTagIds(ids) ? [...new Set(ids)] : [];
  } catch {
    return [];
  }
}
export function dragCount(event: DragEvent, tags = false) {
  const prefix = tags ? 'application/x-ctp-tag-count-' : 'application/x-ctp-count-';
  return Number(event.dataTransfer?.types.find(t => t.startsWith(prefix))?.slice(prefix.length)) || 1;
}
export function tagDropLabel(paths: string[], event?: DragEvent) {
  return (event ? dragCount(event, true) + ' 個標籤' : '標籤') + ' → ' + paths.length + ' 個項目';
}
export async function dropTags(event: DragEvent, paths: string[]) {
  if (!hasTagDrag(event)) return false;
  event.preventDefault();
  event.stopPropagation();
  const ids = draggedTags(event);
  if (!ids.length || !paths.length) return false;
  try {
    await applyTags(paths, ids);
    return true;
  } catch (e) {
    useToast().show('貼標失敗\n' + String(e), 'error');
    return false;
  }
}
