import { api, type FileItem, type Item, type ItemType } from '../api';
import { pathKey } from '../utils/pathKey';
import { resolveEffectiveItemRules } from '../utils/effectiveItemRules';

type ToastType = 'success' | 'error' | 'info';
type RuleTarget = {
  path: string;
  category?: string | null;
  presetTypeId?: number | null;
};

export function useFolderRuleActions(
  itemByPath: (() => Map<string, Item>) | undefined,
  itemTypes: () => ItemType[],
  showToast: (message: string, type?: ToastType) => void,
  hideContextMenu: () => void,
  onApplied?: () => void | Promise<void>
) {
  const applyRulesForTarget = async (target: RuleTarget) => {
    hideContextMenu();
    const items = itemByPath?.() ?? new Map<string, Item>();
    let dbItem = items.get(pathKey(target.path));

    if (!dbItem) {
      try {
        dbItem = await api.getItemByPath(target.path) ?? undefined;
      } catch (e) {
        showToast('讀取失敗: ' + String(e), 'error');
        return;
      }
    }

    if (!dbItem) { showToast('找不到項目，請重新整理', 'error'); return; }
    const types = itemTypes();
    const explicitType = target.presetTypeId != null
      ? types.find(t => t.id === target.presetTypeId)
      : undefined;

    let rules;
    try {
      rules = explicitType?.tagRules ?? await resolveEffectiveItemRules(dbItem, types, target.category);
    } catch (error) {
      showToast('讀取規則失敗 ' + String(error), 'error');
      return;
    }

    if (!rules.length) {
      showToast(dbItem.itemType === 'folder' ? '此資料夾尚未設定預設標籤規則集' : '此項目沒有可套用的標籤規則集', 'info');
      return;
    }

    try {
      // 「套用標籤規則集」語意：只對該 item 自己跑目前規則，不遞迴、不碰子層、不掃 FS。
      // 目錄樹的批次操作由「設定資料夾規則」提供。
      const result = await api.applyRulesToItem(dbItem.id, rules);
      showToast(`已套用 ${result.tagged} 個標籤`, 'success');
      await onApplied?.();
    } catch (e) {
      showToast('套用失敗: ' + String(e), 'error');
    }
  };

  const applyRulesForItem = async (item: FileItem) => {
    const category = itemByPath?.().get(pathKey(item.path))?.category ?? undefined;
    return applyRulesForTarget({ path: item.path, category });
  };

  return { applyRulesForTarget, applyRulesForItem };
}
