import { api, type Item, type ItemType, type TagRuleInput } from '../api';

const parentPathOf = (path: string): string | null => {
  const separator = path.includes('\\') ? '\\' : '/';
  const normalized = path.replace(/\//g, '\\').replace(/\\+$/, '');
  const separatorIndex = normalized.lastIndexOf('\\');
  if (separatorIndex <= 0) return null;

  const parentPath = normalized.slice(0, separatorIndex);
  if (/^[a-z]:$/i.test(parentPath)) return `${parentPath}${separator}`;
  return parentPath.replace(/\\/g, separator);
};

// Rust resolves the full inheritance chain, including explicit stops.
export const resolveEffectiveItemRuleSet = async (
  item: Item,
  types: ItemType[],
  _category?: string | null,
): Promise<ItemType | null> => {
  let folder = item;
  if (item.itemType === 'file') {
    const path = parentPathOf(item.path);
    const parent = path ? await api.getItemByPath(path) : null;
    if (!parent || parent.itemType !== 'folder') return null;
    folder = parent;
  }
  const preset = await api.getFolderRulePreset(folder.id);
  return types.find(type => type.id === preset?.presetTypeId) ?? null;
};

export const resolveEffectiveItemRules = async (
  item: Item,
  types: ItemType[],
  category?: string | null,
): Promise<TagRuleInput[]> => {
  const type = await resolveEffectiveItemRuleSet(item, types, category);
  if (!type) return [];
  if (item.itemType === 'file' && type.extensions?.length
      && !type.extensions.some(ext => item.path.toLowerCase().endsWith('.' + ext.replace(/^\./, '').toLowerCase()))) {
    return [];
  }
  return type.tagRules;
};
