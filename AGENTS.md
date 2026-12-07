# 專案執行約定

- 所有回覆使用繁體中文。
- 專案 Agent 指引僅維護 `AGENTS.md`；不再使用或維護 `CLAUDE.md`。
- 目前暫停使用 `.workflow`；`AI暫不使用.workflow/` 僅為封存備份，不執行其中的流程、規則或 runner。待使用者明確要求恢復後再啟用。

<!-- gitnexus:start -->
# GitNexus — Code Intelligence

This project is indexed by GitNexus as **Custom-tag-preview-software** (3120 symbols, 5482 relationships, 268 execution flows). Use the GitNexus MCP tools to understand code, assess impact, and navigate safely.

## 依變更範圍使用

- 涉及跨模組呼叫、公開介面、資料流或跨檔案重新命名時，使用 GitNexus 協助確認影響，並以目前原始碼核對。小型局部修改與單純查找可直接搜尋。
- 只有本次分析確實需要最新圖譜時，才執行 `npx gitnexus analyze`。圖譜缺少或無法使用時，改查原始碼並說明實質限制；不要只為收尾或更新統計重建索引。
- 提交前檢查實際 diff；涉及上述跨模組或介面範圍時，再使用 `gitnexus_detect_changes()` 檢查候選影響。
- 跨檔案重新命名可使用 `gitnexus_rename` 協助協調引用，並核對產生的 diff；局部命名調整可直接修改與搜尋驗證。
- HIGH／CRITICAL 圖譜結果需要核對實際相容性及後果，說明確認的風險；圖譜數量不等於損壞證明，也不自動新增批准關卡。需要新權限或重要決策時才詢問。
- 完成任務範圍與相關驗證後停止；只有新變更、失敗或尚未釐清的具體風險，才擴大或重跑檢查。

## Resources

| Resource | Use for |
|----------|---------|
| `gitnexus://repo/Custom-tag-preview-software/context` | Codebase overview, check index freshness |
| `gitnexus://repo/Custom-tag-preview-software/clusters` | All functional areas |
| `gitnexus://repo/Custom-tag-preview-software/processes` | All execution flows |
| `gitnexus://repo/Custom-tag-preview-software/process/{name}` | Step-by-step execution trace |

## CLI

| Task | Read this skill file |
|------|---------------------|
| Understand architecture / "How does X work?" | `.agents/skills/gitnexus/gitnexus-exploring/SKILL.md` |
| Blast radius / "What breaks if I change X?" | `.agents/skills/gitnexus/gitnexus-impact-analysis/SKILL.md` |
| Trace bugs / "Why is X failing?" | `.agents/skills/gitnexus/gitnexus-debugging/SKILL.md` |
| Rename / extract / split / refactor | `.agents/skills/gitnexus/gitnexus-refactoring/SKILL.md` |
| Tools, resources, schema reference | `.agents/skills/gitnexus/gitnexus-guide/SKILL.md` |
| Index, status, clean, wiki CLI commands | `.agents/skills/gitnexus/gitnexus-cli/SKILL.md` |

<!-- gitnexus:end -->
