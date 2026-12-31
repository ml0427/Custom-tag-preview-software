//! Per-library organization only. Folder records remain portable tag names.
use crate::storage::{atomic_json, load_json, Library, Store};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use tauri::State;

const FILE: &str = "tag-groups.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagFolder {
    pub(super) id: i64,
    parent_id: Option<i64>,
    name: String,
    expanded: bool,
    pub(super) tag_ids: BTreeSet<i64>,
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GroupChange {
    Create {
        name: String,
        parent_id: Option<i64>,
    },
    Rename {
        id: i64,
        name: String,
    },
    Expand {
        id: i64,
        expanded: bool,
    },
    Move {
        id: i64,
        parent_id: Option<i64>,
        before: Option<i64>,
    },
    Delete {
        id: i64,
    },
    Members {
        id: i64,
        tag_ids: Vec<i64>,
        add: bool,
    },
    CreateTag {
        id: i64,
        name: String,
    },
}

fn validate(groups: &[TagFolder]) -> Result<()> {
    let parents: HashMap<_, _> = groups.iter().map(|g| (g.id, g.parent_id)).collect();
    ensure!(parents.len() == groups.len(), "分組識別碼重複");
    for group in groups {
        ensure!(
            !group.name.trim().is_empty() && group.id > 0,
            "分組資料無效"
        );
        let mut path = HashSet::new();
        let mut current = Some(group.id);
        while let Some(id) = current {
            ensure!(path.insert(id), "分組不能移入自身或子組");
            current = *parents.get(&id).context("找不到上層分組")?;
        }
    }
    Ok(())
}

fn read(lib: &Library) -> Result<Vec<TagFolder>> {
    let groups: Vec<TagFolder> = load_json(&lib.root.join(FILE))?.unwrap_or_default();
    validate(&groups)?;
    Ok(groups)
}

fn find(groups: &mut [TagFolder], id: i64) -> Result<&mut TagFolder> {
    groups
        .iter_mut()
        .find(|g| g.id == id)
        .context("分組已變更，請重新選擇")
}

pub(super) fn change(lib: &mut Library, action: GroupChange) -> Result<Vec<TagFolder>> {
    let mut groups = read(lib)?;
    match action {
        GroupChange::Create { name, parent_id } => {
            let id = loop {
                let id = (RandomState::new().hash_one("tag-group") & ((1 << 52) - 1)) as i64;
                if id > 0 && !groups.iter().any(|g| g.id == id) {
                    break id;
                }
            };
            if let Some(parent) = parent_id {
                find(&mut groups, parent)?.expanded = true;
            }
            groups.push(TagFolder {
                id,
                parent_id,
                name: name.trim().to_owned(),
                expanded: true,
                tag_ids: BTreeSet::new(),
            });
        }
        GroupChange::Rename { id, name } => find(&mut groups, id)?.name = name.trim().to_owned(),
        GroupChange::Expand { id, expanded } => find(&mut groups, id)?.expanded = expanded,
        GroupChange::Move {
            id,
            parent_id,
            before,
        } => {
            let pos = groups
                .iter()
                .position(|g| g.id == id)
                .context("找不到分組")?;
            let mut group = groups.remove(pos);
            group.parent_id = parent_id;
            if let Some(parent) = parent_id {
                find(&mut groups, parent)?.expanded = true;
            }
            let index = if let Some(next) = before {
                groups
                    .iter()
                    .position(|g| g.parent_id == parent_id && g.id == next)
                    .context("分組順序已變更")?
            } else {
                groups.len()
            };
            groups.insert(index, group);
        }
        GroupChange::Delete { id } => {
            let parent = find(&mut groups, id)?.parent_id;
            groups.retain(|g| g.id != id);
            // Preserve children and their memberships.
            for child in groups.iter_mut().filter(|g| g.parent_id == Some(id)) {
                child.parent_id = parent;
            }
        }
        GroupChange::Members { id, tag_ids, add } => {
            let group = find(&mut groups, id)?;
            for tag in tag_ids {
                if add {
                    ensure!(lib.tags.iter().any(|t| t.id == tag), "標籤不存在");
                    group.tag_ids.insert(tag);
                } else {
                    group.tag_ids.remove(&tag);
                }
            }
            if add {
                group.expanded = true;
            }
        }
        GroupChange::CreateTag { id, name } => {
            let group = find(&mut groups, id)?;
            group.tag_ids.insert(super::tags::create(lib, &name)?.id);
            group.expanded = true;
        }
    }
    validate(&groups)?;
    atomic_json(&lib.root.join(FILE), &groups)?;
    Ok(groups)
}

#[tauri::command]
pub async fn get_tag_groups(store: State<'_, Store>) -> Result<Vec<TagFolder>, String> {
    store.run(|lib| read(lib))
}
#[tauri::command]
pub async fn change_tag_group(
    input: GroupChange,
    store: State<'_, Store>,
) -> Result<Vec<TagFolder>, String> {
    store.run(|lib| change(lib, input))
}

// A successful merge inherits all source memberships. Partial merges keep the
// old ID for inaccessible locations as well as the surviving destination ID.
pub(super) fn remap_members(
    lib: &Library,
    ids: &[i64],
    target: Option<i64>,
    retain: bool,
) -> Result<()> {
    let mut groups = read(lib)?;
    let mut changed = false;
    for g in &mut groups {
        for id in ids {
            if g.tag_ids.contains(id) {
                if !retain {
                    changed |= g.tag_ids.remove(id);
                }
                if let Some(next) = target {
                    changed |= g.tag_ids.insert(next);
                }
            }
        }
    }
    if changed {
        atomic_json(&lib.root.join(FILE), &groups)?;
    }
    Ok(())
}

pub type GroupHits = BTreeSet<(i64, String)>;
pub fn assign_groups(lib: &Library, hits: GroupHits) -> Result<()> {
    if hits.is_empty() {
        return Ok(());
    }
    let mut groups = read(lib)?;
    let ids: HashMap<_, _> = lib.tags.iter().map(|t| (&t.name, t.id)).collect();
    let mut changed = false;
    for (group_id, name) in hits {
        // If a rule points to a deleted group, keep its tags. The rule
        // editor shows an explicit warning, never remap it to another group.
        if let (Some(group), Some(tag)) =
            (groups.iter_mut().find(|g| g.id == group_id), ids.get(&name))
        {
            changed |= group.tag_ids.insert(*tag);
        }
    }
    if changed {
        atomic_json(&lib.root.join(FILE), &groups)?;
    }
    Ok(())
}

pub fn destination_tags(lib: &Library, path: &Path) -> Result<(Vec<String>, GroupHits)> {
    use super::folder_rule_presets::{active_type, effective, enabled_for};
    let mut hits = GroupHits::new();
    let dir = path.parent().context("目的目錄無效")?;
    if !lib.policy.managed(dir) {
        return Ok((vec![], hits));
    }
    let name = crate::storage::file_name(path)?;
    if let Some(preset) = effective(lib, dir)? {
        let kind = active_type(lib, &preset).context("目的地規則集不存在")?;
        if enabled_for(&name, &kind.extensions) {
            let rules = super::rules::compile(&kind.tag_rules)?;
            let labels = super::rules::evaluate_grouped(&rules, &name, &mut hits);
            return Ok((labels, hits));
        }
    }
    Ok((vec![], hits))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn add(lib: &mut Library, parent_id: Option<i64>, name: &str) -> Result<i64> {
        Ok(change(
            lib,
            GroupChange::Create {
                parent_id,
                name: name.into(),
            },
        )?
        .last()
        .unwrap()
        .id)
    }
    #[test]
    fn hierarchy_cycle_multi_membership_and_group_removal() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let root = add(&mut lib, None, "作者")?;
        let child = add(&mut lib, Some(root), "新作")?;
        let leaf = add(&mut lib, Some(child), "書籍")?;
        let before = read(&lib)?;
        assert!(change(
            &mut lib,
            GroupChange::Move {
                id: root,
                parent_id: Some(leaf),
                before: None
            }
        )
        .is_err());
        assert_eq!(read(&lib)?, before);
        change(
            &mut lib,
            GroupChange::CreateTag {
                id: root,
                name: "A".into(),
            },
        )?;
        let a = lib.tags[0].id;
        let b = super::super::tags::create(&mut lib, "B")?.id;
        change(
            &mut lib,
            GroupChange::Members {
                id: leaf,
                tag_ids: vec![a, a, b],
                add: true,
            },
        )?;
        change(
            &mut lib,
            GroupChange::Expand {
                id: leaf,
                expanded: false,
            },
        )?;
        let state = change(&mut lib, GroupChange::Delete { id: child })?;
        assert_eq!(state[1].parent_id, Some(root));
        assert!(!state[1].expanded);
        assert_eq!(state[1].tag_ids.len(), 2);
        assert!(state[0].tag_ids.contains(&a));
        super::super::tags::rewrite(&mut lib, a, Some("B"), true)?;
        assert!(read(&lib)?.iter().all(|g| g.tag_ids == BTreeSet::from([b])));
        change(&mut lib, GroupChange::Delete { id: root })?;
        assert_eq!(lib.tags.len(), 1);
        Ok(())
    }
    #[test]
    fn rules_group_existing_and_new_labels_even_if_repeated() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut lib = Library::managed_fixture(tmp.path().join("app"))?;
        let one = add(&mut lib, None, "一")?;
        let two = add(&mut lib, None, "二")?;
        let a = super::super::tags::create(&mut lib, "A")?;
        let mut rule = lib.rules.types[1].tag_rules[0].clone();
        rule.group_id = Some(one);
        let mut other = rule.clone();
        other.group_id = Some(two);
        let rules = super::super::rules::compile(&[rule, other])?;
        let mut hits = GroupHits::new();
        let labels = super::super::rules::evaluate_grouped(&rules, "[A,B,A] book.zip", &mut hits);
        assert_eq!(labels, vec!["A", "B"]);
        let file = tmp.path().join("book.zip");
        std::fs::write(&file, b"A")?;
        lib.edit(&file, |e| e.tags = labels)?;
        assign_groups(&lib, hits.clone())?;
        change(&mut lib, GroupChange::Delete { id: one })?;
        assign_groups(&lib, hits)?;
        assert_eq!(lib.tags.len(), 2);
        let groups = read(&lib)?;
        assert_eq!(groups[0].tag_ids.len(), 2);
        assert!(groups[0].tag_ids.contains(&a.id));
        Ok(())
    }
}
