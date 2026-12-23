import { ref, computed, getCurrentScope, onScopeDispose } from 'vue';
import { api, type DirectoryPage, type Item, type ItemType } from '../api';
import { pathKey } from '../utils/pathKey';
import { useToast } from './useToast';
import { resolveEffectiveItemRules } from '../utils/effectiveItemRules';
import { reconcileDirectory } from './reconcileDirectory';
import type { ExternalChange, OriginalFile } from './externalDiff';
export { computeExternalChanges, type ExternalChange, type ExternalChangeKind } from './externalDiff';

// Both the gallery and health check compare a single directory listing. Stop
// fetching pages once a newer navigation or refresh supersedes this request.
export async function finishDirectoryItems(
  path: string, first: DirectoryPage, isCurrent: () => boolean,
): Promise<Item[]> {
  if (first.nextAfterId === null) return first.content;
  const items = [...first.content];
  let cursor = first.nextAfterId;
  while (isCurrent()) {
    const page = await api.getDirectoryItems(path, cursor);
    items.push(...page.content);
    if (page.nextAfterId === null) break;
    if (page.nextAfterId <= cursor) throw new Error('工作目錄分頁位置無效');
    cursor = page.nextAfterId;
  }
  return items;
}

export function useExternalChanges(sourcePath: () => string | null) {
  const { show, confirm } = useToast();
  const changes = ref<ExternalChange[]>([]);
  const isLoading = ref(false);
  const isFixing = ref(false);
  const loadError = ref(false);
  const dismissedKeys = ref<Set<string>>(new Set());
  let itemTypesCache: ItemType[] | null = null;
  let refreshToken = 0;
  if (getCurrentScope()) onScopeDispose(() => { refreshToken++; });

  const counts = computed(() => ({
    relocated: changes.value.filter(c => c.kind === 'relocated').length,
    untracked: changes.value.filter(c => c.kind === 'untracked').length,
    missing: changes.value.filter(c => c.kind === 'missing').length,
    modified: changes.value.filter(c => c.kind === 'modified').length,
  }));

  const changeKey = (change: ExternalChange) => `${change.kind}::${pathKey(change.path)}`;

  const getItemTypes = async (): Promise<ItemType[]> => {
    itemTypesCache ??= await api.getItemTypes();
    return itemTypesCache;
  };

  const importUntrackedItem = async (path: string): Promise<void> => {
    const item = await api.quickImportItem(path, true);
    const types = await getItemTypes();
    const rules = await resolveEffectiveItemRules(item, types);
    if (rules.length > 0) await api.applyRulesToItem(item.id, rules);
  };

  const refresh = async () => {
    const token = ++refreshToken;
    loadError.value = false;
    const path = sourcePath();
    if (!path) {
      changes.value = [];
      isLoading.value = false;
      return;
    }
    isLoading.value = true;
    try {
      const current = () => token === refreshToken && sourcePath() === path;
      const [fileItems, first] = await Promise.all([
        api.listDirFiles(path),
        api.getDirectoryItems(path),
      ]);
      if (!current()) return;
      const dbItems = await finishDirectoryItems(path, first, current);
      if (!current()) return;
      const { changes: detected } = await reconcileDirectory(path, fileItems, dbItems, current);
      if (!current()) return;
      changes.value = detected.filter(c => !dismissedKeys.value.has(changeKey(c)));
    } catch (e) {
      if (token !== refreshToken || sourcePath() !== path) return;
      console.error('[useExternalChanges] refresh failed', e);
      loadError.value = true;
      changes.value = [];
    } finally {
      if (token === refreshToken) isLoading.value = false;
    }
  };

  const perform = async (action: () => Promise<void>, success: string, question?: string) => {
    if (isFixing.value || isLoading.value) return;
    isFixing.value = true;
    const token = refreshToken;
    try {
      if (question && (!await confirm(question) || token !== refreshToken)) return;
      await action();
      show(success, 'success');
    } catch (e) {
      show('操作失敗，請重新確認：' + String(e), 'error');
    } finally {
      isFixing.value = false;
    }
    if (token === refreshToken) await refresh();
  };

  const importOne = (path: string) => perform(() => importUntrackedItem(path), '已匯入');

  const removeMissingOne = (path: string) => perform(
    async () => {
      const directory = sourcePath();
      const token = refreshToken;
      if (!directory) throw new Error('請重新選擇工作目錄');
      const files = await api.listDirFiles(directory);
      if (token !== refreshToken || directory !== sourcePath()) throw new Error('工作目錄已變更');
      if (files.some(file => pathKey(file.path) === pathKey(path))) throw new Error('項目已恢復，保留原紀錄');
      await api.untrackItem(path, { allowMissing: true });
    }, '已移除紀錄',
    '確定移除紀錄？\n' + path + '\n此項目的標籤關聯、備註與開啟次數會一併移除。若檔案已移動，請先到新位置檢查。',
  );

  const acceptModification = (path: string) => perform(
    () => api.acceptExternalModification(path), '已更新這個檔案的紀錄',
  );

  const confirmMove = (original: OriginalFile, path: string) => perform(
    () => api.confirmExternalMove(original.id, path), '已更新路徑並保留原紀錄',
    (original.verified ? '兩個檔案內容相同。' : '僅檔案大小相同，無法驗證內容。') +
    '確定是同一個檔案並沿用原標籤與備註？\n原位置：' + original.path + '\n新位置：' + path,
  );

  const recheck = () => {
    dismissedKeys.value.clear();
    return refresh();
  };

  const dismissOne = (change: ExternalChange) => {
    const key = changeKey(change);
    dismissedKeys.value.add(key);
    changes.value = changes.value.filter(c => changeKey(c) !== key);
  };

  return {
    changes,
    counts,
    isLoading,
    isFixing,
    loadError,
    refresh,
    recheck,
    confirmMove,
    importOne,
    removeMissingOne,
    acceptModification,
    dismissOne,
  };
}
