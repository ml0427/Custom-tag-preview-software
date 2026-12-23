import { ref } from 'vue';
import { api, type ItemType, type ItemTypeInput } from '../api';
import { useItemTypes } from './useItemTypes';
import { useToast } from './useToast';

export function useCategoryManage() {
    const { itemTypes, load, invalidate } = useItemTypes();
    const { show: showToast, confirm: confirmDialog } = useToast();

    const selected = ref<ItemType | null>(null);
    const isNew = ref(false);
    const saving = ref(false);

    const form = ref<{ name: string; icon: string; displayName: string; color: string; example: string; extensions: string[]; tagRules: Array<{ matchType: string; pattern: string; tagName: string }> }>({
        name: '', icon: '📁', displayName: '', color: '', example: '', extensions: [], tagRules: [],
    });
    const extInput = ref('');

    const selectFirst = () => {
        if (itemTypes.value.length > 0) selectType(itemTypes.value[0]);
        else startNew();
    };

    const selectType = (t: ItemType) => {
        selected.value = t;
        isNew.value = false;
        form.value = {
            name: t.name, icon: t.icon, displayName: t.displayName, color: t.color ?? '',
            example: t.example ?? '',
            extensions: [...t.extensions],
            tagRules: (t.tagRules ?? []).map(r => ({ matchType: r.matchType, pattern: r.pattern, tagName: r.tagName })),
        };
        extInput.value = '';
    };

    const startNew = () => {
        selected.value = null;
        isNew.value = true;
        form.value = { name: '', icon: '📁', displayName: '', color: '', example: '', extensions: [], tagRules: [] };
        extInput.value = '';
    };

    const addRule = () => {
        form.value.tagRules.push({ matchType: 'prefix', pattern: '', tagName: '' });
    };

    const removeRule = (i: number) => {
        form.value.tagRules.splice(i, 1);
    };

    const addExt = () => {
        const ext = extInput.value.trim().toLowerCase().replace(/^\./, '');
        if (ext && !form.value.extensions.includes(ext)) {
            form.value.extensions.push(ext);
        }
        extInput.value = '';
    };

    const removeExt = (ext: string) => {
        form.value.extensions = form.value.extensions.filter(e => e !== ext);
    };

    const save = async () => {
        if (saving.value) return false;
        if (!form.value.displayName.trim()) { showToast('請填寫顯示名稱', 'error'); return false; }
        if (isNew.value && !form.value.name.trim()) { showToast('請填寫識別名稱', 'error'); return false; }
        if (isNew.value && !/^[a-z0-9_]+$/.test(form.value.name)) { showToast('識別名稱只能使用小寫英數字與底線', 'error'); return false; }

        const extChanged = !isNew.value && selected.value &&
            JSON.stringify([...selected.value.extensions].sort()) !== JSON.stringify([...form.value.extensions].sort());

        saving.value = true;
        try {
            const input: ItemTypeInput = {
                name: form.value.name,
                icon: form.value.icon || '📁',
                displayName: form.value.displayName,
                color: form.value.color || null,
                example: form.value.example,
                extensions: form.value.extensions,
                tagRules: form.value.tagRules.map(r => ({ name: '', matchType: r.matchType, pattern: r.pattern, tagName: r.tagName })),
            };
            if (isNew.value) {
                const created = await api.createItemType(input);
                invalidate();
                await load(true);
                const t = itemTypes.value.find(x => x.id === created.id);
                if (t) selectType(t);
                if (form.value.extensions.length > 0) {
                    showToast('已儲存。請重新掃描來源資料夾，讓新副檔名生效。', 'success');
                } else {
                    showToast('已儲存', 'success');
                }
            } else if (selected.value) {
                const updated = await api.updateItemType(selected.value.id, input);
                invalidate();
                await load(true);
                const t = itemTypes.value.find(x => x.id === updated.id);
                if (t) selectType(t);
                if (extChanged) {
                    showToast('已儲存。副檔名已變更，請重新掃描來源資料夾讓更動生效。', 'success');
                } else {
                    showToast('已儲存', 'success');
                }
            }
            return true;
        } catch (e: any) {
            showToast('儲存失敗：' + (e?.message ?? e), 'error');
            return false;
        } finally {
            saving.value = false;
        }
    };

    const deleteType = async (t: ItemType) => {
        if (saving.value) return false;
        saving.value = true;
        try {
            const warning = t.isBuiltin ? '這是內建規則集，刪除後不會自動恢復。' : '';
            if (!await confirmDialog(`確定刪除「${t.displayName}」規則集？\n${warning}這會一併刪除其中的規則，並解除資料夾預設綁定。檔案與已套用的標籤都會保留。`)) return false;
            await api.deleteItemType(t.id);
            invalidate();
            await load(true);
            if (selected.value?.id === t.id) selectFirst();
            showToast('已刪除規則集', 'success');
            return true;
        } catch (e: any) {
            showToast('刪除失敗：' + (e?.message ?? e), 'error');
            return false;
        } finally {
            saving.value = false;
        }
    };

    return {
        itemTypes,
        load,
        selected,
        isNew,
        saving,
        form,
        extInput,
        selectFirst,
        selectType,
        startNew,
        addRule,
        removeRule,
        addExt,
        removeExt,
        save,
        deleteType
    };
}
