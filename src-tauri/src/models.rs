use serde::{Deserialize, Serialize};

// Unified Item — replaces Comic + Folder
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: i64,
    pub path: String,
    pub item_type: String, // 'file' | 'folder'
    pub name: String,
    pub file_size: Option<i64>,
    pub file_modified_at: Option<i64>, // Unix timestamp (seconds)
    pub cover_cache_path: Option<String>,
    pub fingerprint: Option<String>,
    pub note: Option<String>,
    pub category: Option<String>,
    pub exists_on_disk: bool,
    pub missing_since: Option<String>,
    pub last_seen_at: Option<String>,
    pub open_count: i64,
    pub import_at: String,
    pub tags: Vec<Tag>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: i64,
    pub path: String,
    pub last_sync: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub file_size: Option<u64>,
    pub modified_time: Option<String>,
    pub modified_seconds: Option<i64>,
    pub extension: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub content: Vec<T>,
    pub total_pages: i64,
    pub total_elements: i64,
    pub number: i64,
    pub size: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TagRule {
    pub id: i64,
    pub name: String,
    pub match_type: String, // 'prefix' | 'suffix' | 'contains' | 'regex'
    pub pattern: String,
    pub tag_name: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TagRuleInput {
    pub name: String,
    pub match_type: String,
    pub pattern: String,
    pub tag_name: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ItemType {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub display_name: String,
    pub color: Option<String>,
    pub example: String,
    pub is_builtin: bool,
    pub extensions: Vec<String>,
    pub tag_rules: Vec<TagRuleInput>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemTypeInput {
    pub name: String,
    pub icon: String,
    pub display_name: String,
    pub color: Option<String>,
    pub example: String,
    pub extensions: Vec<String>,
    pub tag_rules: Vec<TagRuleInput>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderRulePreset {
    pub folder_item_id: i64,
    pub preset_type_id: i64,
    pub preset_name: String,
    pub preset_display_name: String,
    pub preset_icon: String,
    pub apply_to_subfolders: bool,
    pub apply_to_files: bool,
    pub file_extensions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderRulePresetInput {
    pub folder_item_id: i64,
    pub preset_type_id: i64,
    pub apply_to_subfolders: bool,
    pub apply_to_files: bool,
    pub file_extensions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanPreviewItem {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub proposed_tags: Vec<String>,
    pub added_tags: Vec<String>,
    pub removed_tags: Vec<String>,
    pub is_new: bool,
    pub snapshot: String,
}
