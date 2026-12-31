import type { Tag } from '../api';
import { emptyFilter, groupKeys, readSavedFilters, validTagIds } from './galleryFilters';

// Legacy WebView preferences use SQLite row IDs. Always keep them in their own
// namespace, even when the standalone migration hasn't run yet.
export const preferenceKey = (key: string) => 'ctp:v2:' + key;
const filters = ['workspace', 'tags'].map(scope => 'gallery:' + scope + ':saved-filters');
const shortcuts = ['gallery:pinned-tags', 'gallery:recent-tags'];
const done = preferenceKey('preferences-migrated');

function readIds(storage: Storage, key: string): number[] {
  try {
    const value: unknown = JSON.parse(storage.getItem(key) ?? '[]');
    return validTagIds(value) ? value : [];
  } catch {
    return [];
  }
}

export function hasLegacyPreferences(storage: Storage) {
  return storage.getItem(done) !== '1' &&
    [...filters, ...shortcuts].some(key => storage.getItem(key) !== null);
}

export function migrateTagPreferences(storage: Storage, mapping: Record<string, string>, tags: Tag[]) {
  if (!hasLegacyPreferences(storage) || !Object.keys(mapping).length) return;
  const byName = new Map(tags.map(tag => [tag.name, tag.id]));
  let unresolved = 0;
  const translate = (id: number) => {
    const name = mapping[String(id)];
    const next = name === undefined ? undefined : byName.get(name);
    if (next === undefined) unresolved++;
    return next;
  };
  for (const key of shortcuts) {
    const old = readIds(storage, key);
    const target = preferenceKey(key);
    const imported = readIds(storage, target + ':migrated');
    const mapped: number[] = [];
    for (const id of old) {
      if (imported.includes(id)) continue;
      const next = translate(id);
      if (next !== undefined) {
        mapped.push(next);
        imported.push(id);
      }
    }
    if (!mapped.length) continue;
    const merged = [...new Set([...readIds(storage, target), ...mapped])];
    storage.setItem(target, JSON.stringify(key.endsWith('recent-tags') ? merged.slice(0, 10) : merged));
    storage.setItem(target + ':migrated', JSON.stringify(imported));
  }
  for (const key of filters) {
    const target = preferenceKey(key);
    const current = readSavedFilters(storage.getItem(target));
    const doneKey = target + ':migrated';
    const imported = readIds(storage, doneKey);
    readSavedFilters(storage.getItem(key)).forEach((filter, i) => {
      if (imported.includes(i + 1) || current.some(entry => entry.name === filter.name)) return;
      const translated = emptyFilter();
      for (const group of groupKeys) {
        for (const id of filter.tags[group]) {
          const next = translate(id);
          // Do not broaden a query by dropping a missing inclusion or exclusion.
          if (next === undefined) return;
          translated[group].push(next);
        }
      }
      current.push({ ...filter, tags: translated });
      imported.push(i + 1);
    });
    storage.setItem(target, JSON.stringify(current));
    storage.setItem(doneKey, JSON.stringify(imported));
  }
  if (!unresolved) storage.setItem(done, '1');
  return unresolved;
}
