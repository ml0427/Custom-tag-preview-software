import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api, type ItemType } from '../api';
import { useCategoryManage } from './useCategoryManage';

const toast = vi.hoisted(() => ({ confirm: vi.fn(), show: vi.fn() }));
vi.mock('./useToast', () => ({ useToast: () => toast }));
vi.mock('../api', () => ({ api: { deleteItemType: vi.fn(), getItemTypes: vi.fn(), updateItemType: vi.fn() } }));

const folder: ItemType = {
    id: 1, name: 'default', displayName: '一般資料夾', icon: '📁', color: null,
    example: '', extensions: [], tagRules: [], isBuiltin: true,
};
const comic = { ...folder, id: 2, name: 'comic', displayName: '漫畫' };

describe('規則集刪除', () => {
    beforeEach(() => vi.resetAllMocks());

    it('編輯規則時保留原說明與穩定分組 ID', async () => {
        const state = useCategoryManage();
        const rule = { name: '作品類型', matchType: 'prefix', pattern: 'ABC', tagName: '作品', groupId: 8 };
        const existing = { ...comic, tagRules: [rule] };
        state.selectType(existing);
        vi.mocked(api.updateItemType).mockResolvedValue(existing);
        vi.mocked(api.getItemTypes).mockResolvedValue([existing]);
        await state.save();
        expect(api.updateItemType).toHaveBeenCalledWith(existing.id, expect.objectContaining({ tagRules: [rule] }));
    });

    it('取消確認保留內建規則集與未儲存內容', async () => {
        const state = useCategoryManage();
        state.selectType(folder);
        state.addRule();
        toast.confirm.mockResolvedValue(false);
        expect(await state.deleteType(folder)).toBe(false);
        expect(toast.confirm).toHaveBeenCalledWith(expect.stringContaining('一般資料夾'));
        expect(api.deleteItemType).not.toHaveBeenCalled();
        expect(state.form.value.tagRules).toHaveLength(1);
        expect(state.saving.value).toBe(false);
    });

    it('刪除兩個內建規則集後切到空白新增表單，避免重複刪除', async () => {
        const state = useCategoryManage();
        state.selectType(folder);
        toast.confirm.mockResolvedValue(true);
        vi.mocked(api.getItemTypes).mockResolvedValueOnce([comic]).mockResolvedValueOnce([]);
        const first = state.deleteType(folder);
        expect(await state.deleteType(folder)).toBe(false);
        expect(await first).toBe(true);
        expect(state.selected.value?.name).toBe('comic');
        expect(await state.deleteType(comic)).toBe(true);
        expect(vi.mocked(api.deleteItemType).mock.calls).toEqual([[1], [2]]);
        expect(state.selected.value).toBeNull();
        expect(state.isNew.value).toBe(true);
        expect(state.form.value.displayName).toBe('');
        expect(state.saving.value).toBe(false);
    });

    it('刪除失敗保留選取並允許重試', async () => {
        const state = useCategoryManage();
        state.selectType(comic);
        toast.confirm.mockResolvedValue(true);
        vi.mocked(api.deleteItemType).mockRejectedValueOnce(new Error('locked'));
        expect(await state.deleteType(comic)).toBe(false);
        expect(state.selected.value?.id).toBe(comic.id);
        expect(toast.show).toHaveBeenCalledWith(expect.stringContaining('locked'), 'error');
        expect(state.saving.value).toBe(false);
    });
});
