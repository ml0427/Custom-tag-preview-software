import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api, type Item, type ItemType, type FolderRulePreset } from '../api';
import { useRenameTagSync } from './useRenameTagSync';

const toast = vi.hoisted(() => ({ show: vi.fn(), confirm: vi.fn() }));
vi.mock('./useToast', () => ({ useToast: () => toast }));
vi.mock('../api', () => ({ api: {
  getItemTypes: vi.fn(), getFolderRulePreset: vi.fn(), getItemByPath: vi.fn(), syncRenamedItemTags: vi.fn(),
} }));
const mocked = vi.mocked(api);
const before = { id: 7, name: '[デコ助18号] Book', path: 'C:/Library/book.zip', itemType: 'file', category: 'comic' } as Item;
const after = { ...before, name: '[デコ助] Book' };
const rules = [{ name: 'author', matchType: 'regex_capture', pattern: '^\\[(.*?)\\]', tagName: '' }];
const changes = { added: ['デコ助'], removed: ['デコ助18号'] };

describe('rename tag confirmation', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocked.getItemTypes.mockResolvedValue([{ id: 4, name: 'comic', tagRules: rules } as ItemType]);
    mocked.getItemByPath.mockResolvedValue({ id: 2, itemType: 'folder' } as Item);
    mocked.getFolderRulePreset.mockResolvedValue({ presetTypeId: 4 } as FolderRulePreset);
    mocked.syncRenamedItemTags.mockResolvedValue(changes);
  });

  it.each([true, false])('previews before applying and forwards the choice %s', async choice => {
    let answer!: (value: boolean) => void;
    toast.confirm.mockReturnValue(new Promise<boolean>(resolve => { answer = resolve; }));
    const pending = useRenameTagSync().syncTagsAfterRename(before, after);
    await vi.waitFor(() => expect(toast.confirm).toHaveBeenCalledOnce());
    expect(mocked.syncRenamedItemTags).toHaveBeenCalledTimes(1);
    expect(toast.confirm).toHaveBeenCalledWith(expect.stringContaining('移除：デコ助18号'), {
      confirmLabel: '同步變更', cancelLabel: '只新增', skipLabel: '不變更標籤',
    });
    answer(choice);
    await pending;
    expect(mocked.syncRenamedItemTags).toHaveBeenLastCalledWith(7, before.name, after.name, rules, choice);
  });

  it('does not prompt or write when the tag results are unchanged', async () => {
    mocked.syncRenamedItemTags.mockResolvedValue({ added: [], removed: [] });
    await useRenameTagSync().syncTagsAfterRename(before, after);
    expect(toast.confirm).not.toHaveBeenCalled();
    expect(mocked.syncRenamedItemTags).toHaveBeenCalledTimes(1);
  });

  it('groups an existing label on rename without adding or removing tags', async () => {
    const grouped = [{ ...rules[0], groupId: 42 }];
    mocked.getItemTypes.mockResolvedValue([{ id: 4, name: 'comic', tagRules: grouped } as ItemType]);
    mocked.syncRenamedItemTags.mockResolvedValue({ added: [], removed: [] });
    await useRenameTagSync().syncTagsAfterRename(before, after);
    expect(toast.confirm).not.toHaveBeenCalled();
    expect(mocked.syncRenamedItemTags).toHaveBeenLastCalledWith(7, before.name, after.name, grouped, false);
  });

  it('uses the parent preset for uncategorized files', async () => {
    mocked.getItemByPath.mockResolvedValueOnce({ id: 2, itemType: 'folder' } as Item);
    mocked.getFolderRulePreset.mockResolvedValueOnce({ presetTypeId: 4 } as FolderRulePreset);
    toast.confirm.mockResolvedValue(false);
    await useRenameTagSync().syncTagsAfterRename(before, { ...after, category: null });
    expect(mocked.getItemByPath).toHaveBeenCalledWith('C:/Library');
    expect(mocked.getFolderRulePreset).toHaveBeenCalledWith(2);
    expect(mocked.syncRenamedItemTags).toHaveBeenLastCalledWith(7, before.name, after.name, rules, false);
  });

  it('leaves tags untouched when the user chooses not to change them', async () => {
    toast.confirm.mockResolvedValue(null);
    await useRenameTagSync().syncTagsAfterRename(before, after);
    expect(mocked.syncRenamedItemTags).toHaveBeenCalledTimes(1);
    expect(mocked.syncRenamedItemTags).toHaveBeenCalledWith(7, before.name, after.name, rules);
  });

  it('does not run implicit filename extraction when no rules are assigned', async () => {
    mocked.getItemTypes.mockResolvedValue([]);
    toast.confirm.mockResolvedValue(true);
    await useRenameTagSync().syncTagsAfterRename(before, after);
    expect(mocked.syncRenamedItemTags).not.toHaveBeenCalled();
    expect(toast.confirm).not.toHaveBeenCalled();
  });

  it('reports tag sync errors while allowing the saved name to refresh', async () => {
    mocked.syncRenamedItemTags.mockRejectedValue(new Error('db unavailable'));
    await expect(useRenameTagSync().syncTagsAfterRename(before, after)).resolves.toBeUndefined();
    expect(toast.show).toHaveBeenCalledWith(expect.stringContaining('名稱已更新，但標籤同步失敗'), 'error');
    expect(toast.confirm).not.toHaveBeenCalled();
  });
});
