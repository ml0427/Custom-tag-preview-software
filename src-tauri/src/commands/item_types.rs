use crate::{
    models::{ItemType, ItemTypeInput, TagRuleInput},
    storage::{Library, Rules, Store},
};
use anyhow::{ensure, Result};
use std::hash::{BuildHasher, RandomState};
use tauri::State;

fn next_id(types: &[ItemType]) -> i64 {
    // Mobile presets must not silently bind to the same ordinal on another machine.
    loop {
        let id = (RandomState::new().hash_one("folder-rule") & ((1 << 52) - 1)) as i64;
        if id > 0 && !types.iter().any(|t| t.id == id) {
            return id;
        }
    }
}

pub fn default_rules() -> Rules {
    let mut types = vec![ItemType {
        id: next_id(&[]),
        name: "default".into(),
        icon: "📁".into(),
        display_name: "一般資料夾".into(),
        color: None,
        example: String::new(),
        is_builtin: true,
        extensions: Vec::new(),
        tag_rules: Vec::new(),
    }];
    types.push(ItemType {
        id: next_id(&types),
        name: "comic".into(),
        icon: "📚".into(),
        display_name: "漫畫".into(),
        color: None,
        example: "[作者、系列] 作品.zip".into(),
        is_builtin: true,
        extensions: ["zip", "rar", "7z", "cbz", "cbr"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        tag_rules: vec![TagRuleInput {
            group_id: None,
            name: "檔名前方括號".into(),
            match_type: "regex_capture".into(),
            pattern: r"^\s*[\[【](.*?)[\]】]".into(),
            tag_name: String::new(),
        }],
    });
    Rules {
        types,
        legacy: Vec::new(),
    }
}

#[tauri::command]
pub async fn get_item_types(store: State<'_, Store>) -> Result<Vec<ItemType>, String> {
    Ok(store.lock().map_err(|e| e.to_string())?.rules.types.clone())
}

fn persist(lib: &mut Library, types: Vec<ItemType>) -> Result<()> {
    let old = std::mem::replace(&mut lib.rules.types, types);
    if let Err(e) = lib.save_rules() {
        lib.rules.types = old;
        return Err(e);
    }
    Ok(())
}

fn save(lib: &mut Library, id: Option<i64>, input: ItemTypeInput) -> Result<ItemType> {
    let mut types = lib.rules.types.clone();
    let existing = match id {
        Some(id) => Some(
            types
                .iter()
                .find(|t| t.id == id)
                .ok_or_else(|| anyhow::anyhow!("找不到規則集"))?,
        ),
        None => None,
    };
    if let Some(old) = existing {
        ensure!(old.name == input.name, "不可變更規則集識別名稱");
    } else {
        ensure!(
            !input.name.is_empty()
                && input
                    .name
                    .bytes()
                    .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || v == b'_'),
            "規則集識別名稱無效"
        );
    }
    ensure!(!input.display_name.trim().is_empty(), "請填寫顯示名稱");
    ensure!(
        !types
            .iter()
            .any(|t| Some(t.id) != id && t.name == input.name),
        "規則集識別名稱重複"
    );
    super::rules::compile(&input.tag_rules)?;
    let mut extensions: Vec<_> = input
        .extensions
        .iter()
        .map(|s| s.trim().trim_start_matches('.').to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    extensions.sort();
    extensions.dedup();
    let item = ItemType {
        id: id.unwrap_or_else(|| next_id(&types)),
        name: input.name,
        icon: input.icon,
        display_name: input.display_name,
        color: input.color,
        example: input.example,
        is_builtin: existing.is_some_and(|t| t.is_builtin),
        extensions,
        tag_rules: input.tag_rules,
    };
    if let Some(old) = types.iter_mut().find(|t| t.id == item.id) {
        *old = item.clone()
    } else {
        types.push(item.clone())
    }
    persist(lib, types)?;
    Ok(item)
}

#[tauri::command]
pub async fn create_item_type(
    input: ItemTypeInput,
    store: State<'_, Store>,
) -> Result<ItemType, String> {
    store.run(|lib| save(lib, None, input))
}

#[tauri::command]
pub async fn update_item_type(
    id: i64,
    input: ItemTypeInput,
    store: State<'_, Store>,
) -> Result<ItemType, String> {
    store.run(|lib| save(lib, Some(id), input))
}

#[tauri::command]
pub async fn delete_item_type(id: i64, store: State<'_, Store>) -> Result<(), String> {
    store.run(|lib| {
        let mut types = lib.rules.types.clone();
        types.retain(|t| t.id != id);
        if types.len() == lib.rules.types.len() {
            anyhow::bail!("找不到指定的規則集");
        }
        persist(lib, types)
    })
}
