use super::tag_groups::{assign_groups, GroupHits};
use crate::{
    models::TagRuleInput,
    storage::{Library, Store},
};
use anyhow::{ensure, Context, Result};
use regex::Regex;
use tauri::State;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagRuleTestHit {
    pub index: usize,
    pub match_type: String,
    pub pattern: String,
    pub tags: Vec<String>,
    pub error: Option<String>,
}

// Compile once per batch. No implicit filename parser: all paths use the same rules.
pub(super) struct Matcher {
    pattern: Regex,
    fixed_label: Option<String>,
    group_id: Option<i64>,
}

impl Matcher {
    fn new(rule: &TagRuleInput) -> Result<Self> {
        let escaped = regex::escape(&rule.pattern);
        let pattern = match rule.match_type.as_str() {
            "prefix" => format!("^{escaped}"),
            "suffix" => format!("{escaped}$"),
            "contains" => escaped,
            "regex" | "regex_capture" => rule.pattern.clone(),
            _ => anyhow::bail!("不支援的比對方式"),
        };
        ensure!(
            !pattern.is_empty() && !rule.pattern.is_empty(),
            "請填寫比對模式"
        );
        let pattern = Regex::new(&pattern)?;
        let fixed_label = if rule.match_type == "regex_capture" {
            ensure!(pattern.captures_len() > 1, "正規擷取需要至少一組括號");
            None
        } else {
            ensure!(!rule.tag_name.trim().is_empty(), "請填寫標籤名稱");
            Some(rule.tag_name.trim().to_owned())
        };
        Ok(Self {
            pattern,
            fixed_label,
            group_id: rule.group_id,
        })
    }

    fn labels(&self, name: &str, tags: &mut Vec<String>) {
        if let Some(fixed) = &self.fixed_label {
            if self.pattern.is_match(name) && !tags.contains(fixed) {
                tags.push(fixed.clone());
            }
        } else if let Some(capture) = self.pattern.captures(name).and_then(|c| c.get(1)) {
            for label in capture
                .as_str()
                .split([',', '(', ')', '（', '）', '、'])
                .map(str::trim)
            {
                if !label.is_empty() && !tags.iter().any(|tag| tag == label) {
                    tags.push(label.to_owned());
                }
            }
        }
    }
}

pub(super) fn compile(rules: &[TagRuleInput]) -> Result<Vec<Matcher>> {
    rules
        .iter()
        .enumerate()
        .map(|(i, rule)| Matcher::new(rule).with_context(|| format!("第 {} 條規則無效", i + 1)))
        .collect()
}

pub(super) fn evaluate(matchers: &[Matcher], name: &str) -> Vec<String> {
    evaluate_grouped(matchers, name, &mut GroupHits::new())
}

pub(super) fn evaluate_grouped(
    matchers: &[Matcher],
    name: &str,
    hits: &mut GroupHits,
) -> Vec<String> {
    let mut tags = Vec::new();
    for matcher in matchers {
        if let Some(id) = matcher.group_id {
            let mut matched = Vec::new();
            matcher.labels(name, &mut matched);
            for label in matched {
                hits.insert((id, label.clone()));
                if !tags.contains(&label) {
                    tags.push(label);
                }
            }
        } else {
            matcher.labels(name, &mut tags);
        }
    }
    tags
}

#[tauri::command]
pub async fn test_tag_rules(
    name: String,
    rules: Vec<TagRuleInput>,
) -> Result<Vec<TagRuleTestHit>, String> {
    let mut hits = Vec::new();
    for (index, rule) in rules.into_iter().enumerate() {
        let mut tags = Vec::new();
        let error = match Matcher::new(&rule) {
            Ok(matcher) => {
                matcher.labels(name.trim(), &mut tags);
                None
            }
            Err(err) => Some(err.to_string()),
        };
        if error.is_some() || !tags.is_empty() {
            hits.push(TagRuleTestHit {
                index,
                match_type: rule.match_type,
                pattern: rule.pattern,
                tags,
                error,
            });
        }
    }
    Ok(hits)
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameTagChanges {
    added: Vec<String>,
    removed: Vec<String>,
}

fn diff(matchers: &[Matcher], before: &str, after: &str, current: &[String]) -> RenameTagChanges {
    let old = evaluate(matchers, before);
    let new = evaluate(matchers, after);
    RenameTagChanges {
        removed: old
            .into_iter()
            .filter(|tag| !new.contains(tag) && current.contains(tag))
            .collect(),
        added: new
            .into_iter()
            .filter(|tag| !current.contains(tag))
            .collect(),
    }
}

fn require_rules_for_item(lib: &Library, path: &std::path::Path) -> Result<()> {
    let dir = if path.is_dir() {
        path
    } else {
        path.parent().context("找不到上層資料夾")?
    };
    super::folder_rule_presets::require_full(lib, dir)
}

fn sync_rename(
    lib: &mut Library,
    id: i64,
    previous: &str,
    expected: &str,
    rules: &[TagRuleInput],
    mode: Option<bool>,
) -> Result<RenameTagChanges> {
    let path = lib.path(id)?;
    require_rules_for_item(lib, &path)?;
    let item = lib.item(&path)?;
    ensure!(
        item.name == expected && item.exists_on_disk,
        "名稱已再次變更，請重新檢查標籤"
    );
    let current = item.tags.into_iter().map(|t| t.name).collect::<Vec<_>>();
    let compiled = compile(rules)?;
    let changes = diff(&compiled, previous, expected, &current);
    if let Some(replace) = mode {
        if !changes.added.is_empty() || (replace && !changes.removed.is_empty()) {
            lib.edit(&path, |entry| {
                if replace {
                    entry.tags.retain(|t| !changes.removed.contains(t));
                }
                entry.tags.extend(changes.added.iter().cloned());
            })?;
        }
        let mut hits = GroupHits::new();
        evaluate_grouped(&compiled, expected, &mut hits);
        assign_groups(lib, hits)?;
    }
    Ok(changes)
}

#[tauri::command]
pub async fn sync_renamed_item_tags(
    item_id: i64,
    previous_name: String,
    expected_name: String,
    rules: Vec<TagRuleInput>,
    apply_mode: Option<bool>,
    store: State<'_, Store>,
) -> Result<RenameTagChanges, String> {
    store.run(|lib| {
        if apply_mode.is_some() {
            super::undo::merge_rename();
        }
        sync_rename(
            lib,
            item_id,
            &previous_name,
            &expected_name,
            &rules,
            apply_mode,
        )
    })
}

#[tauri::command]
pub async fn apply_rules_to_item(
    item_id: i64,
    rules: Vec<TagRuleInput>,
    store: State<'_, Store>,
) -> Result<serde_json::Value, String> {
    store.run(|lib| {
        let path = lib.path(item_id)?;
        require_rules_for_item(lib, &path)?;
        let item = lib.item(&path)?;
        ensure!(item.exists_on_disk, "找不到指定的項目");
        let mut hits = GroupHits::new();
        let labels = evaluate_grouped(&compile(&rules)?, &item.name, &mut hits);
        let mut tagged = 0;
        if !labels.is_empty() {
            lib.edit(&path, |entry| {
                for tag in labels {
                    if !entry.tags.contains(&tag) {
                        entry.tags.push(tag);
                        tagged += 1;
                    }
                }
            })?;
            assign_groups(lib, hits)?;
        }
        Ok(serde_json::json!({
            "added": tagged,
            "updated": i32::from(tagged > 0),
            "removed": 0,
            "tagged": tagged
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn capture() -> TagRuleInput {
        TagRuleInput {
            group_id: None,
            name: "作者".into(),
            match_type: "regex_capture".into(),
            pattern: r"^\s*[\[【](.*?)[\]】]".into(),
            tag_name: String::new(),
        }
    }
    #[test]
    fn capture_requires_explicit_rule() {
        assert!(evaluate(&[], "[A,B] Book").is_empty());
        let m = compile(&[capture()]).unwrap();
        assert_eq!(evaluate(&m, "【A（B）、B】Book"), vec!["A", "B"]);
        assert!(evaluate(&m, "Book [A]").is_empty());
        assert!(compile(&[TagRuleInput {
            pattern: "[".into(),
            ..capture()
        }])
        .is_err());
        assert!(compile(&[TagRuleInput {
            pattern: "foo".into(),
            ..capture()
        }])
        .is_err());
    }
    #[test]
    fn rename_diff_preserves_unrelated_labels() {
        let m = compile(&[capture()]).unwrap();
        let changes = diff(
            &m,
            "[Old,A] book",
            "[A,New] book",
            &["Old".into(), "A".into(), "Keep".into()],
        );
        assert_eq!(changes.added, vec!["New"]);
        assert_eq!(changes.removed, vec!["Old"]);
    }

    #[test]
    fn explicit_rules_and_rename_check_live_policy() -> Result<()> {
        use crate::policy::Mode;
        let tmp = tempfile::tempdir()?;
        let store = Store::open(tmp.path().join("app"))?;
        let mut lib = store.lock()?;
        let dir = tmp.path().join("books");
        std::fs::create_dir(&dir)?;
        let name = "[Author] test.zip";
        let path = dir.join(name);
        std::fs::write(&path, b"x")?;
        let id = lib.register(&path);
        for mode in [None, Some(Mode::Tags)] {
            if let Some(value) = mode {
                lib.policy.set(&dir, Some(value))?;
            }
            assert!(require_rules_for_item(&lib, &dir).is_err());
            assert!(require_rules_for_item(&lib, &path).is_err());
            assert!(sync_rename(&mut lib, id, "test.zip", name, &[capture()], Some(true)).is_err());
            assert!(!dir.join(".ctp").exists());
        }
        lib.policy.set(&dir, Some(Mode::Full))?;
        sync_rename(&mut lib, id, "test.zip", name, &[capture()], Some(true))?;
        assert_eq!(lib.read(&dir)?.files[name].tags, vec!["Author"]);
        Ok(())
    }
}
