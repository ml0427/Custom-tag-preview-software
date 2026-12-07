import { ref, shallowReadonly } from 'vue';
import { api, type ItemType } from '../api';
import { ITEM_CATEGORIES_ENABLED } from '../featureFlags';

const itemTypes = ref<ItemType[]>([]);
let loaded = false;

const DEFAULT_TYPE: ItemType = {
    id: 0,
    name: 'default',
    icon: '📁',
    displayName: '一般資料夾',
    color: null,
    example: '',
    isBuiltin: true,
    extensions: [],
    tagRules: [],
};

export function useItemTypes() {
    const load = async (force = false) => {
        if (loaded && !force) return;
        itemTypes.value = await api.getItemTypes();
        loaded = true;
    };

    const getTypeConfig = (name: string | null | undefined): ItemType => {
        const found = itemTypes.value.find(t => t.name === (name ?? 'default'));
        return found ?? DEFAULT_TYPE;
    };

    const getTypeByExtension = (ext: string | null | undefined): ItemType | null => {
        // 規則集的副檔名用於套用範圍，暫不再拿來決定檔案類型與圖示。
        if (!ITEM_CATEGORIES_ENABLED || !ext) return null;
        const lower = ext.toLowerCase();
        return itemTypes.value.find(t => t.extensions.includes(lower)) ?? null;
    };

    const invalidate = () => { loaded = false; };

    return {
        itemTypes: shallowReadonly(itemTypes),
        load,
        getTypeConfig,
        getTypeByExtension,
        invalidate,
    };
}
