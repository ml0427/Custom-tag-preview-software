import { api, type FileItem, type Item, type ItemType } from '../api';
import { findNearestTrackedParent } from '../utils/effectiveItemRules';
import { pathKey } from '../utils/pathKey';
import { computeExternalChanges, type ExternalChange, type OriginalFile } from './externalDiff';

// All new files in one directory share the same parent preset. New folders
// have no assigned preset. There is no implicit fallback to a built-in type.
async function fileRules(path: string): Promise<ItemType | undefined> {
  const types = await api.getItemTypes();
  if (!types.some(type => type.tagRules.length)) return;
  const parent = await findNearestTrackedParent(path);
  if (!parent) return;
  const preset = await api.getFolderRulePreset(parent.id);
  return types.find(t => t.id === preset?.presetTypeId);
}

const indexing = new Set<number>();
async function indexFiles(items: Item[], changes: ExternalChange[], current: () => boolean) {
  const excluded = new Set(changes.flatMap(c => [pathKey(c.path), ...(c.originals ?? []).map(o => pathKey(o.path))]));
  const ids = items.filter(i => i.itemType === 'file' && !i.fingerprint && !excluded.has(pathKey(i.path))).map(i => i.id);
  for (let start = 0; start < ids.length && current(); start += 32) {
    const chunk = ids.slice(start, start + 32).filter(id => !indexing.has(id));
    if (!chunk.length) continue;
    chunk.forEach(id => indexing.add(id));
    try {
      await api.indexLocalFingerprints(chunk);
    } finally {
      chunk.forEach(id => indexing.delete(id));
    }
  }
}

export async function reconcileDirectory(path: string, files: FileItem[], items: Item[], isCurrent: () => boolean) {
  const diff = computeExternalChanges(path, files, items);
  const added = diff.filter(c => c.kind === 'untracked');
  const imported: Item[] = [];
  const candidates = new Map<string, OriginalFile[]>();
  const paired = new Set<string>();
  const file = added.find(c => c.itemType === 'file');
  const preset = file ? await fileRules(file.path) : undefined;
  const extensions = preset?.extensions.map(ext => '.' + ext.replace(/^\./, '').toLowerCase()) ?? [];
  const plain: string[] = [];
  const matching: string[] = [];
  for (const entry of added) {
    const applies = entry.itemType === 'file' && preset?.tagRules.length &&
      (!extensions.length || extensions.some(ext => entry.name.toLowerCase().endsWith(ext)));
    (applies ? matching : plain).push(entry.path);
  }
  for (const paths of [plain, matching]) {
    const rules = paths === matching && preset ? preset.tagRules : [];
    for (let i = 0; i < paths.length && isCurrent(); i += 200) {
      const batch = await api.intakeNewItems(paths.slice(i, i + 200), rules);
      imported.push(...batch.imported);
      for (const match of batch.matches) {
        candidates.set(pathKey(match.path), match.originals);
        match.originals.forEach(o => paired.add(pathKey(o.path)));
      }
    }
  }
  const tracked = new Set(imported.map(i => pathKey(i.path)));
  const changes: ExternalChange[] = [];
  for (const change of diff) {
    const key = pathKey(change.path);
    if (tracked.has(key) || (change.kind === 'missing' && paired.has(key))) continue;
    const originals = candidates.get(key);
    changes.push(originals
      ? { ...change, kind: 'relocated', originals, message: '可能已移動或重新命名，請核對原紀錄' }
      : change);
  }
  const result = imported.length ? [...items, ...imported] : items;
  void indexFiles(result, changes, isCurrent).catch(error => console.warn('檔案指紋建立失敗', error));
  return { items: result, changes };
}
