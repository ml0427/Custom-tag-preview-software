use super::rule_plan::{self, FolderPlan, RuleChoice};
use crate::{
    models::{FolderRulePreset, ItemType},
    storage::{Library, Store},
};
use anyhow::{ensure, Result};
use std::path::{Path, PathBuf};
use tauri::State;

pub(super) fn active_type<'a>(lib: &'a Library, preset: &FolderRulePreset) -> Option<&'a ItemType> {
    lib.rules
        .types
        .iter()
        .find(|t| t.id == preset.preset_type_id && t.name == preset.preset_name)
}

pub(super) fn require_full(lib: &Library, dir: &Path) -> Result<()> {
    ensure!(
        lib.policy.managed(dir),
        "「{}」尚未啟用完整管理，請先將此位置設為完整管理再套用規則。",
        dir.display()
    );
    Ok(())
}

fn inherited(lib: &Library, dir: &Path) -> Result<Option<(PathBuf, FolderRulePreset)>> {
    if !lib.policy.managed(dir) {
        return Ok(None);
    }
    for parent in dir.ancestors().skip(1) {
        // Explicitly enabling a descendant does not bridge an unmanaged ancestor.
        if !lib.policy.managed(parent) {
            break;
        }
        if let Some(preset) = crate::storage::read_metadata(parent)?.preset {
            return Ok((preset.apply_to_subfolders && preset.preset_type_id > 0)
                .then(|| (parent.to_owned(), preset)));
        }
    }
    Ok(None)
}

pub(super) fn effective(lib: &Library, dir: &Path) -> Result<Option<FolderRulePreset>> {
    if !lib.policy.managed(dir) {
        return Ok(None);
    }
    if let Some(preset) = lib.read(dir)?.preset {
        Ok((preset.preset_type_id > 0).then_some(preset))
    } else {
        Ok(inherited(lib, dir)?.map(|(_, p)| p))
    }
}

pub(super) fn enabled_for(filename: &str, exts: &[String]) -> bool {
    let lower = filename.to_lowercase();
    exts.is_empty()
        || exts
            .iter()
            .any(|ext| lower.ends_with(&format!(".{}", ext.trim_start_matches('.').to_lowercase())))
}

#[tauri::command]
pub async fn get_folder_rule_preset(
    folder_item_id: i64,
    store: State<'_, Store>,
) -> Result<Option<FolderRulePreset>, String> {
    let lib = store.lock().map_err(|e| e.to_string())?;
    let path = lib.path(folder_item_id).map_err(|e| e.to_string())?;
    let Some(mut preset) = effective(&lib, &path).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let Some(t) = active_type(&lib, &preset) else {
        return Ok(None);
    };
    preset.folder_item_id = folder_item_id;
    preset.file_extensions = t.extensions.clone();
    Ok(Some(preset))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    local: Option<FolderRulePreset>,
    parent: Option<String>,
    inherited: Option<FolderRulePreset>,
}

#[tauri::command]
pub async fn folder_rule_settings(
    path: String,
    store: State<'_, Store>,
) -> Result<Settings, String> {
    let lib = store.lock().map_err(|e| e.to_string())?;
    let dir = Path::new(&path);
    let local = lib.read(dir).map_err(|e| e.to_string())?.preset;
    let inherited = inherited(&lib, dir).map_err(|e| e.to_string())?;
    Ok(Settings {
        local,
        parent: inherited
            .as_ref()
            .map(|(p, _)| p.to_string_lossy().into_owned()),
        inherited: inherited.map(|(_, p)| p),
    })
}

pub(super) fn selection(
    lib: &Library,
    dir: &Path,
    input: &RuleChoice,
) -> Result<Option<FolderRulePreset>> {
    require_full(lib, dir)?;
    let Some(id) = input.preset_id else {
        return Ok(inherited(lib, dir)?.map(|(_, p)| p));
    };
    let t = lib.rules.types.iter().find(|t| t.id == id);
    ensure!(id == 0 || t.is_some(), "找不到指定規則集，請重新選擇");
    Ok(Some(FolderRulePreset {
        // The owning directory, not an absolute path or persistent ID, identifies the folder.
        folder_item_id: 0,
        preset_type_id: id,
        preset_name: t.map(|v| v.name.clone()).unwrap_or_default(),
        preset_display_name: t.map(|v| v.display_name.clone()).unwrap_or_default(),
        preset_icon: t.map(|v| v.icon.clone()).unwrap_or_default(),
        apply_to_subfolders: id > 0 && input.recursive,
        apply_to_files: id > 0,
        file_extensions: Vec::new(),
    }))
}

#[tauri::command]
pub async fn preview_folder_rules(
    input: RuleChoice,
    store: State<'_, Store>,
) -> Result<FolderPlan, String> {
    let lib = store.lock().map_err(|e| e.to_string())?;
    rule_plan::build(&lib, &input)
        .map(|p| p.preview)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn apply_folder_rules(
    input: RuleChoice,
    expected: Option<String>,
    store: State<'_, Store>,
) -> Result<FolderPlan, String> {
    store.run(|lib| rule_plan::apply(lib, &input, expected))
}

#[cfg(test)]
pub fn apply_new_files(
    lib: &mut Library,
    dir: &Path,
    files: &[crate::models::FileItem],
) -> Result<()> {
    let mut data = lib.read(dir)?;
    apply_discovered(lib, dir, files, &mut data)
}
pub(super) fn apply_discovered(
    lib: &mut Library,
    dir: &Path,
    files: &[crate::models::FileItem],
    data: &mut crate::storage::Metadata,
) -> Result<()> {
    if !lib.policy.managed(dir) {
        return Ok(());
    }
    let active = match &data.preset {
        Some(p) if p.preset_type_id == 0 => None,
        Some(p) => Some(p.clone()),
        None => inherited(lib, dir)?.map(|(_, p)| p),
    };
    let Some(preset) = active else { return Ok(()) };
    let Some(t) = active_type(lib, &preset) else {
        anyhow::bail!(
            "本機缺少規則集「{}」，請在資料夾規則重新指定",
            preset.preset_display_name
        )
    };
    let mut changed = false;
    let mut hits = super::tag_groups::GroupHits::new();
    let rules = super::rules::compile(&t.tag_rules)?;
    for file in files {
        if file.is_dir
            || !crate::storage::valid_name(&file.name)
            || !enabled_for(&file.name, &t.extensions)
        {
            continue;
        }
        if !data.evaluated.insert(file.name.clone()) {
            continue;
        }
        changed = true;
        let tags = super::rules::evaluate_grouped(&rules, &file.name, &mut hits);
        if tags.is_empty() {
            continue;
        }
        let e = data.files.entry(file.name.clone()).or_default();
        if e.size.is_none() {
            e.size = file.file_size.map(|v| v as i64);
            e.mtime = file.modified_seconds;
        }
        for tag in tags {
            if !e.tags.contains(&tag) {
                e.tags.push(tag);
            }
        }
    }
    if changed {
        lib.commit(dir, data.clone())?;
        super::tag_groups::assign_groups(lib, hits)?;
    }
    Ok(())
}
