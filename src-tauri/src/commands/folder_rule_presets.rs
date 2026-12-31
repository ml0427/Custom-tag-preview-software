use super::rule_plan::{self, FolderPlan, RuleChoice};
use crate::{
    models::{FolderRulePreset, ItemType},
    storage::{Library, Store},
};
use anyhow::{ensure, Result};
use std::path::Path;
use tauri::State;

pub(super) fn active_type<'a>(lib: &'a Library, preset: &FolderRulePreset) -> Option<&'a ItemType> {
    lib.rules
        .types
        .iter()
        .find(|t| t.id == preset.preset_type_id && t.name == preset.preset_name)
}

pub(super) fn require_full(lib: &Library, dir: &Path) -> Result<()> {
    lib.policy.require_write(dir)
}

pub(super) fn effective(lib: &Library, dir: &Path) -> Result<Option<FolderRulePreset>> {
    let data = lib.read(dir)?;
    Ok(binding(dir, &data)?.filter(|b| b.preset_type_id > 0))
}

// A local binding (including an empty selection) is authoritative. Unseen children
// copy the nearest snapshot. Older portable records only cascade when recursive.
pub(super) fn binding(
    dir: &Path,
    data: &crate::storage::Metadata,
) -> Result<Option<FolderRulePreset>> {
    if let Some(p) = &data.preset {
        return Ok(Some(p.clone()));
    }
    // Walk only until the first saved decision. A known, unbound child
    // is a boundary even when a grandparent has an active rule.
    let mut child = dir;
    while let Some(parent) = child.parent() {
        if crate::platform::linked(child) {
            return Ok(None);
        }
        if let Some(mut p) = crate::storage::read_metadata(parent)?.preset {
            if p.preset_type_id > 0
                && (p.independent || p.apply_to_subfolders)
                && !p
                    .known_children
                    .contains(&crate::storage::file_name(child)?)
            {
                p.known_children.clear();
                return Ok(Some(p));
            }
            return Ok(None);
        }
        child = parent;
    }
    Ok(None)
}

pub(super) struct Compiled {
    pub sets: Vec<(Vec<String>, Vec<super::rules::Matcher>)>,
    pub files: bool,
    pub folders: bool,
}
impl Compiled {
    pub fn new(lib: &Library, p: &FolderRulePreset) -> Result<Self> {
        let mut sets = vec![];
        for b in std::iter::once(p).chain(&p.additional) {
            if b.preset_type_id == 0 {
                continue;
            }
            if let Some(t) = active_type(lib, b) {
                sets.push((t.extensions.clone(), super::rules::compile(&t.tag_rules)?));
            }
        }
        Ok(Self {
            sets,
            files: !p.independent || p.apply_to_files,
            folders: p.folders,
        })
    }
    pub fn matches(&self, name: &str, folder: bool) -> bool {
        if folder {
            self.folders
        } else {
            self.files && self.sets.iter().any(|(ext, _)| enabled_for(name, ext))
        }
    }
    pub fn labels(
        &self,
        name: &str,
        folder: bool,
        hits: &mut super::tag_groups::GroupHits,
    ) -> Vec<String> {
        if !self.matches(name, folder) {
            return vec![];
        }
        let mut tags = vec![];
        for (ext, rules) in &self.sets {
            if folder || enabled_for(name, ext) {
                tags.extend(super::rules::evaluate_grouped(rules, name, hits));
            }
        }
        tags.sort();
        tags.dedup();
        tags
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
    let local = effective(&lib, dir).map_err(|e| e.to_string())?;
    Ok(Settings {
        local,
        parent: None,
        inherited: None,
    })
}

pub(super) fn selection(lib: &Library, input: &RuleChoice) -> Result<FolderRulePreset> {
    let mut all = vec![];
    for id in input
        .preset_ids
        .iter()
        .copied()
        .chain(input.preset_id)
        .filter(|id| *id > 0)
    {
        if all
            .iter()
            .any(|p: &FolderRulePreset| p.preset_type_id == id)
        {
            continue;
        }
        let t = lib
            .rules
            .types
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| anyhow::anyhow!("找不到規則集，請重新選擇"))?;
        all.push(FolderRulePreset {
            preset_type_id: id,
            preset_name: t.name.clone(),
            preset_display_name: t.display_name.clone(),
            preset_icon: t.icon.clone(),
            ..Default::default()
        });
    }
    let mut p = if all.is_empty() {
        FolderRulePreset::default()
    } else {
        all.remove(0)
    };
    p.additional = all;
    p.apply_to_files = input.files;
    p.folders = input.folders;
    p.independent = true;
    Ok(p)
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
    if (input.existing || !input.paths.is_empty()) && expected.is_none() {
        return Err("請先預覽解析結果".into());
    }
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
    let Some(mut p) = binding(dir, data)? else {
        return Ok(());
    };
    if p.preset_type_id == 0 {
        return Ok(());
    }
    let compiled = Compiled::new(lib, &p)?;
    if compiled.sets.is_empty() {
        anyhow::bail!(
            "找不到規則集「{}」，請在「資料夾標籤套用規則設定」重新選擇",
            p.preset_display_name
        )
    }
    let mut changed = data.preset.is_none();
    let mut hits = super::tag_groups::GroupHits::new();
    let mut child_template = p.clone();
    child_template.known_children.clear();
    for file in files {
        if !crate::storage::valid_name(&file.name) {
            continue;
        }
        if file.is_dir {
            if (!p.independent && !p.apply_to_subfolders && !p.folders)
                || p.known_children.contains(&file.name)
            {
                continue;
            }
            let path = dir.join(&file.name);
            if !path.is_dir() || super::rule_plan::is_link(&std::fs::symlink_metadata(&path)?) {
                continue;
            }
            let mut child = lib.read(&path)?;
            let mut dirty = false;
            if child.preset.is_none() && (p.independent || p.apply_to_subfolders) {
                child.preset = Some(child_template.clone());
                dirty = true;
            }
            let tags = compiled.labels(&file.name, true, &mut hits);
            if !tags.is_empty() {
                child.folder.tags.extend(tags);
                dirty = true;
            }
            if dirty {
                lib.commit(&path, child)?
            }
            p.known_children.insert(file.name.clone());
            changed = true;
            continue;
        }
        if !data.evaluated.insert(file.name.clone()) {
            continue;
        }
        changed = true;
        let tags = compiled.labels(&file.name, false, &mut hits);
        if tags.is_empty() {
            continue;
        }
        let e = data.files.entry(file.name.clone()).or_default();
        if e.size.is_none() {
            e.size = file.file_size.map(|v| v as i64);
            e.mtime = file.modified_seconds;
        }
        e.tags.extend(tags);
        e.tags.sort();
        e.tags.dedup();
    }
    let missing = std::iter::once(&p)
        .chain(&p.additional)
        .filter(|b| active_type(lib, b).is_none())
        .map(|b| b.preset_display_name.clone())
        .collect::<Vec<_>>();
    if changed {
        data.preset = Some(p);
        lib.commit(dir, data.clone())?;
        super::tag_groups::assign_groups(lib, hits)?;
    }
    ensure!(
        missing.is_empty(),
        "找不到規則集「{}」，請在「資料夾標籤套用規則設定」重新選擇",
        missing.join("、")
    );
    Ok(())
}
