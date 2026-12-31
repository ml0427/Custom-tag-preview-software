// api.ts
import { invoke } from '@tauri-apps/api/core';

export interface Tag {
    id: number;
    name: string;
}

// Unified Item — replaces Comic + Folder
export interface Item {
    managed?: boolean;
    id: number;
    path: string;
    itemType: 'file' | 'folder';
    name: string;
    fileSize: number | null;
    fileModifiedAt: number | null;   // Unix timestamp (seconds)
    coverCachePath: string | null;
    fingerprint: string | null;
    note: string | null;
    category: string | null;
    existsOnDisk: boolean;
    missingSince: string | null;
    lastSeenAt: string | null;
    openCount: number;
    importAt: string;
    tags: Tag[];
    originals?: { id: number; path: string; verified: boolean }[];
}

export interface FileItem {
    settling?: boolean;
    name: string;
    path: string;
    isDir: boolean;
    fileSize: number | null;
    modifiedTime: string | null;
    modifiedSeconds?: number | null;
    extension: string | null;
}

export interface Page<T> {
    content: T[];
    totalPages: number;
    totalElements: number;
    number: number;
    size: number;
}

export interface DirectoryPage {
    warnings?: string[];
    content: Item[];
    nextAfterId: number | null;
}

export interface TagCount {
    id: number;
    count: number;
}

export interface TagRuleInput {
    groupId?: number | null;
    name: string;
    matchType: string;
    pattern: string;
    tagName: string;
}

export interface TagRuleTestHit {
    index: number;
    matchType: string;
    pattern: string;
    tags: string[];
    error: string | null;
}

export interface ItemType {
    id: number;
    name: string;
    icon: string;
    displayName: string;
    color: string | null;
    example: string;
    isBuiltin: boolean;
    extensions: string[];
    tagRules: TagRuleInput[];
}

export interface ItemTypeInput {
    name: string;
    icon: string;
    displayName: string;
    color: string | null;
    example: string;
    extensions: string[];
    tagRules: TagRuleInput[];
}

export interface FolderRulePreset {
    folderItemId: number;
    presetTypeId: number;
    presetName: string;
    presetDisplayName: string;
    presetIcon: string;
    applyToSubfolders: boolean;
    applyToFiles: boolean;
    fileExtensions: string[];
}

export type IndexStatus = 'ok' | 'damaged' | 'partial';
export interface IndexProgress {
    folders: number;
    items: number;
    errors: string[];
    cancelled: boolean;
}

export const api = {
    // ── Items (primary API) ───────────────────────────────────────────────────
    async getItems(
        page = 0,
        size = 200,
        tagIds?: number[],
        sortBy?: string,
        sortDir?: string,
        sourcePath?: string,
        itemType?: string,
        includeMissing = false,
        search?: string,
        frequentOnly?: boolean,
        anyTagIds?: number[],
        excludeTagIds?: number[],
        focusItemId?: number,
    ): Promise<Page<Item>> {
        return await invoke<Page<Item>>('get_items', {
            page,
            size,
            tagIds,
            ...(anyTagIds?.length ? { anyTagIds } : {}),
            ...(excludeTagIds?.length ? { excludeTagIds } : {}),
            ...(focusItemId !== undefined ? { focusItemId } : {}),
            sortBy,
            sortDir,
            sourcePath,
            itemType,
            includeMissing,
            ...(search !== undefined ? { search } : {}),
            ...(frequentOnly !== undefined ? { frequentOnly } : {}),
        });
    },

    async getDirectoryItems(path: string, afterId?: number): Promise<DirectoryPage> {
        return await invoke<DirectoryPage>('get_directory_items', { path, afterId });
    },

    async getItem(id: number): Promise<Item> {
        return await invoke<Item>('get_item', { id });
    },

    async getItemByPath(path: string): Promise<Item | null> {
        return await invoke<Item | null>('get_item_by_path', { path });
    },

    async setItemsTag(itemIds: number[], tagId: number, add: boolean): Promise<number> {
        return await invoke<number>('set_items_tag', { itemIds, tagId, add });
    },

    async tagItem(itemId: number, tagId: number): Promise<void> {
        await invoke('tag_item', { itemId, tagId });
    },

    async untagItem(itemId: number, tagId: number): Promise<void> {
        await invoke('untag_item', { itemId, tagId });
    },

    async renameItem(id: number, name: string): Promise<Item> {
        return await invoke<Item>('rename_item', { id, name });
    },

    async getItemImages(id: number): Promise<string[]> {
        return await invoke<string[]>('get_item_images', { id });
    },

    async getItemImageBase64(id: number, imagePath: string): Promise<string> {
        return await invoke<string>('get_item_image_base64', { id, imagePath });
    },

    async getArchiveImagesByPath(path: string): Promise<string[]> {
        return await invoke<string[]>('get_archive_images_by_path', { path });
    },

    async getArchiveImageBase64ByPath(path: string, imagePath: string): Promise<string> {
        return await invoke<string>('get_archive_image_base64_by_path', { path, imagePath });
    },

    async setItemCover(id: number, imagePath: string): Promise<void> {
        await invoke('set_item_cover', { id, imagePath });
    },

    async getCoverBase64(id: number): Promise<string> {
        return await invoke<string>('get_cover_base64', { id });
    },

    async getZipCoverByPath(path: string): Promise<string> {
        return await invoke<string>('get_zip_cover_by_path', { path });
    },

    /// 確保縮圖快取存在（comic-cache:// 的前置作業）
    async ensureThumbCache(id: number): Promise<string> {
        return invoke<string>('ensure_thumb_cache', { id });
    },

    // ── Tags ──────────────────────────────────────────────────────────────────
    async getTags(): Promise<Tag[]> {
        return await invoke<Tag[]>('get_tags');
    },

    async createTag(name: string): Promise<Tag> {
        return await invoke<Tag>('create_tag', { name });
    },

    async deleteTag(id: number): Promise<void> {
        await invoke('delete_tag', { id });
    },

    async deleteEmptyTags(): Promise<number> {
        return await invoke<number>('delete_empty_tags');
    },

    async renameTag(id: number, name: string): Promise<Tag> {
        return await invoke<Tag>('rename_tag', { id, name });
    },
    async mergeTags(sourceId: number, targetId: number): Promise<void> {
        await invoke('merge_tags', { sourceId, targetId });
    },

    async searchTags(query: string): Promise<Tag[]> {
        return await invoke<Tag[]>('search_tags', { query });
    },

    async getTagCounts(): Promise<TagCount[]> {
        return await invoke<TagCount[]>('get_tag_counts');
    },

    // ── Navigation and the rebuildable search index
    listDrives: () => invoke<string[]>('list_drives'),
    legacyTagMap: () => invoke<Record<string, string>>('legacy_tag_map'),
    indexStatus: () => invoke<IndexStatus>('index_status'),
    rebuildIndex: (paths: string[], full: boolean) => invoke<IndexProgress>('rebuild_index', { paths, full }),
    cancelScan: () => invoke('cancel_scan'),

    // ── Item-level mutations ──────────────────────────────────────────────────
    async setItemCategory(id: number, category: string): Promise<void> {
        await invoke('set_item_category', { id, category });
    },

    async setItemNote(id: number, note: string, previous?: string): Promise<void> {
        await invoke('set_item_note', { id, note, previous });
    },

    async trashItem(path: string, opts?: { allowMissing?: boolean }): Promise<void> {
        await invoke('trash_item', { path, allowMissing: opts?.allowMissing ?? false });
    },

    // ── File system ───────────────────────────────────────────────────────────
    async openFile(path: string): Promise<void> {
        await invoke('open_file', { path });
    },

    /** 在檔案總管中顯示（選中路徑） */
    async openInExplorer(path: string): Promise<void> {
        await invoke('open_in_explorer', { path });
    },

    async listSubdirs(path: string): Promise<string[]> {
        return await invoke<string[]>('list_subdirs', { path });
    },

    async listDirFiles(path: string): Promise<FileItem[]> {
        return await invoke<FileItem[]>('list_dir_files', { path });
    },

    async confirmExternalMove(id: number, path: string): Promise<void> {
        return invoke('confirm_external_move', { id, path });
    },

    async acceptExternalModification(path: string): Promise<void> {
        return invoke('accept_external_modification', { path });
    },

    dismissMove: (path: string) => invoke<void>('dismiss_move', { path }),
    removeMissing: (path: string) => invoke<void>('remove_missing', { path }),

    async recordItemOpen(path: string): Promise<void> {
        await invoke('record_item_open', { path });
    },

    async getImageBase64ByPath(path: string): Promise<string> {
        return await invoke<string>('get_image_base64_by_path', { path });
    },

    // ── Tag rules & scan wizard ───────────────────────────────────────────────
    async testTagRules(name: string, rules: TagRuleInput[]): Promise<TagRuleTestHit[]> {
        return await invoke<TagRuleTestHit[]>('test_tag_rules', { name, rules });
    },
    async applyRulesToItem(itemId: number, rules: TagRuleInput[]): Promise<{ added: number; updated: number; removed: number; tagged: number }> {
        return await invoke('apply_rules_to_item', { itemId, rules });
    },

    async syncRenamedItemTags(itemId: number, previousName: string, expectedName: string, rules: TagRuleInput[], applyMode: boolean | null = null): Promise<{ added: string[]; removed: string[] }> {
        return await invoke('sync_renamed_item_tags', { itemId, previousName, expectedName, rules, applyMode });
    },

    // ── Folder default rule presets ───────────────────────────────────────────
    async getFolderRulePreset(folderItemId: number): Promise<FolderRulePreset | null> {
        return await invoke<FolderRulePreset | null>('get_folder_rule_preset', { folderItemId });
    },

    // ── Item Types ────────────────────────────────────────────────────────────
    async getItemTypes(): Promise<ItemType[]> {
        return await invoke<ItemType[]>('get_item_types');
    },

    async createItemType(input: ItemTypeInput): Promise<ItemType> {
        return await invoke<ItemType>('create_item_type', { input });
    },

    async updateItemType(id: number, input: ItemTypeInput): Promise<ItemType> {
        return await invoke<ItemType>('update_item_type', { id, input });
    },

    async deleteItemType(id: number): Promise<void> {
        await invoke('delete_item_type', { id });
    },

    // ── Debug mode ────────────────────────────────────────────────────────────
    async getDebugMode(): Promise<boolean> {
        return await invoke<boolean>('get_debug_mode');
    },

    async setDebugMode(enabled: boolean): Promise<void> {
        await invoke('set_debug_mode', { enabled });
    },

    async getDebugLogPath(): Promise<string> {
        return await invoke<string>('get_debug_log_path');
    },

    async openDebugLog(): Promise<void> {
        await invoke('open_debug_log');
    },

    async clearDebugLog(): Promise<void> {
        await invoke('clear_debug_log');
    },

}
