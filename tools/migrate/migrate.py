"""Offline converter for the pre-portable 覽得找 SQLite library. Python 3.10+."""
from __future__ import annotations

import argparse
import contextlib
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3
import stat
import sys
import tempfile
from collections import defaultdict
from dataclasses import dataclass

APP_ID = "com.comic.manager.software"
BRACKETS = dict(name="檔名前方括號", matchType="regex_capture",
                pattern=r"^\s*[\[【](.*?)[\]】]", tagName="")
MAX_ID = 2**53 - 1


def key(path: Path) -> str:
    return str(path).replace("\\", "/").rstrip("/").lower()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def valid_name(name: str) -> bool:
    return (name.lower() not in ("", ".", "..", ".ctp") and
            not name.endswith((" ", ".")) and
            not re.search(r'[\x00-\x1f\\/<>:"|?*]', name))


def plain(path: Path, directory=False) -> bool:
    try:
        info = path.lstat()
    except FileNotFoundError:
        return False
    require(not (getattr(info, "st_file_attributes", 0) & 0x400), f"略過重新解析點 {path}")
    expected = stat.S_ISDIR if directory else stat.S_ISREG
    require(expected(info.st_mode), f"非一般檔案或目錄 {path}")
    return True


def check_ctp(directory: Path):
    require(plain(directory, True), "資料夾不存在或未連線")
    ctp = directory / ".ctp"
    if plain(ctp, True):
        data = plain(ctp / "metadata.json")
        thumbnails = plain(ctp / "thumbnails", True)
        require(data or thumbnails or not any(ctp.iterdir()), "已有不明用途的 .ctp 目錄")


def create_ctp(directory: Path):
    check_ctp(directory)
    ctp = directory / ".ctp"
    if not plain(ctp, True):
        ctp.mkdir()
        if os.name == "nt":
            kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
            if not kernel32.SetFileAttributesW(ctypes.c_wchar_p(str(ctp)), 2):
                raise ctypes.WinError(ctypes.get_last_error())


def load(path: Path):
    if not plain(path):
        return None
    obj = json.loads(path.read_bytes())
    require(obj is not None, f"無效資料 {path}")
    return obj


@dataclass
class Write:
    target: Path
    before: object
    value: object
    folder: Path | None = None

    def commit(self):
        if self.folder is not None:
            create_ctp(self.folder)
        else:
            self.target.parent.mkdir(parents=True, exist_ok=True)
        # Across runs an edited or damaged document must never be overwritten.
        with tempfile.NamedTemporaryFile(dir=self.target.parent, prefix=".ctp-tmp-",
                                         delete=False) as out:
            tmp = Path(out.name)
            try:
                out.write(json.dumps(self.value, ensure_ascii=False,
                                     separators=(",", ":"), allow_nan=False).encode())
                out.flush()
                os.fsync(out.fileno())
            except BaseException:
                out.close()
                tmp.unlink(missing_ok=True)
                raise
        try:
            require(load(tmp) == self.value, "暫存檔驗證失敗")
            require(load(self.target) == self.before, "預覽後已被修改，請重新執行")
            os.replace(tmp, self.target)
        finally:
            tmp.unlink(missing_ok=True)


def snapshot(db: Path):
    """Use a single read transaction. Do not invoke the app's schema initializer."""
    require(db.is_file(), f"找不到舊資料庫 {db}")
    expected = {
        "items": {"id", "path", "item_type"},
        "tags": {"id", "name"},
        "item_tags": {"item_id", "tag_id"},
    }
    optional = ("item_types", "type_extensions", "category_tag_rules",
                "folder_rule_presets", "tag_rules")
    with contextlib.closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as con:
        con.row_factory = sqlite3.Row
        con.execute("PRAGMA query_only=ON")
        con.execute("PRAGMA trusted_schema=OFF")
        con.execute("BEGIN")
        require(con.execute("PRAGMA user_version").fetchone()[0] in (0, 1), "不支援的舊庫版本")
        require(con.execute("PRAGMA quick_check").fetchone()[0] == "ok", "資料庫檢查失敗")
        names = {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        for table, columns in expected.items():
            require(table in names, f"缺少資料表 {table}")
            found = {r[1] for r in con.execute(f"PRAGMA table_info({table})")}
            require(columns <= found, f"不支援的資料表結構 {table}")
        return {table: ([dict(r) for r in con.execute(f"SELECT * FROM {table}")]
                        if table in names else []) for table in (*expected, *optional)}


def by_id(rows):
    return sorted(rows, key=lambda row: row["id"])


def rule(row):
    return dict(name=row.get("name") or "", matchType=row["match_type"],
                pattern=row["pattern"], tagName=row.get("tag_name") or "")


def stable_id(definition):
    data = json.dumps(definition, ensure_ascii=False, sort_keys=True).encode()
    return int.from_bytes(hashlib.sha256(data).digest()[:6], "big") + 1


def merge_rules(db, existing):
    """Content-based IDs avoid binding a portable preset to an unrelated local rule."""
    require(existing is None or isinstance(existing, dict), "rules.json 格式不符")
    result = dict(existing) if existing is not None else {}
    require(isinstance(result.get("types", []), list) and isinstance(result.get("legacy", []), list),
            "rules.json 格式不符")
    types = list(result.get("types", []))
    by_name = {r["name"]: r for r in types}
    used_ids = {r["id"] for r in types}
    mapped = {}

    def add_type(candidate):
        name = candidate["name"]
        identifier = stable_id(candidate)
        if name in by_name:
            if all(by_name[name].get(k) == v for k, v in candidate.items()):
                return by_name[name]
            name = f"{name}_import_{identifier}"
            candidate.update(name=name, displayName=candidate["displayName"] + "（舊版）")
            if name in by_name:
                require(all(by_name[name].get(k) == v for k, v in candidate.items()),
                        f"移轉的規則集已變更 {name}")
                return by_name[name]
        require(identifier not in used_ids, f"規則集 ID 衝突 {name}")
        entry = dict(id=identifier, **candidate)
        types.append(entry)
        used_ids.add(identifier)
        by_name[name] = entry
        return entry

    extensions = defaultdict(list)
    for row in db["type_extensions"]:
        extensions[row["type_id"]].append(row["extension"])
    rules = defaultdict(list)
    for row in by_id(db["category_tag_rules"]):
        rules[row["category_name"]].append(rule(row))
    for old in by_id(db["item_types"]):
        items = rules[old["name"]]
        if items and not any(r["matchType"] == BRACKETS["matchType"] and
                             r["pattern"] == BRACKETS["pattern"] for r in items):
            items = [BRACKETS] + items
        mapped[old["id"]] = add_type(dict(
            name=old["name"], icon=old.get("icon") or "📁",
            displayName=old["display_name"], color=old.get("color"),
            example=old.get("example") or "", isBuiltin=bool(old.get("is_builtin")),
            extensions=sorted(extensions[old["id"]]), tagRules=items))
    legacy = list(result.get("legacy", []))
    old_rules = [dict(id=r["id"], **rule(r)) for r in by_id(db["tag_rules"])]
    for old in old_rules:
        if any(all(r[k] == old[k] for k in BRACKETS) for r in legacy):
            continue
        identifier = old["id"]
        if any(r["id"] == identifier for r in legacy):
            identifier = max(r["id"] for r in legacy) + 1
        legacy.append(dict(old, id=identifier))
    if old_rules:
        add_type(dict(name="legacy", icon="📁", displayName="舊版掃描規則",
                      color=None, example="", isBuiltin=False, extensions=[],
                      tagRules=[BRACKETS] + [rule(r) for r in by_id(db["tag_rules"])]))
    result.update(types=types, legacy=legacy)
    return result, mapped


def preset(binding, mapped):
    item = mapped[binding["preset_type_id"]]
    exts = [ext.strip() for ext in (binding.get("file_extensions") or "").split(",")
            if ext.strip()]
    return dict(folderItemId=0, presetTypeId=item["id"], presetName=item["name"],
                presetDisplayName=item["displayName"], presetIcon=item["icon"],
                applyToSubfolders=bool(binding["apply_to_subfolders"]),
                applyToFiles=bool(binding["apply_to_files"]), fileExtensions=exts)


def entry(row, tags):
    fingerprint = row.get("fingerprint") or ""
    category = row.get("category") or "default"
    return dict(tags=sorted(set(tags)), note=row.get("note") or "",
                cover=row.get("cover_cache_path") or None, size=row.get("file_size"),
                mtime=row.get("file_modified_at"),
                fingerprint=fingerprint if re.fullmatch(r"sha256:[0-9a-f]{64}", fingerprint) else None,
                category=None if category == "default" else category)


def meaningful(record):
    return any(record[field] for field in ("tags", "note", "cover", "category"))


class Plan:
    def __init__(self, source: Path, destination: Path, roots=()):
        self.source = source.absolute()
        self.destination = destination.absolute()
        self.roots = [p.absolute() for p in roots]
        self.writes: list[Write] = []
        self.errors = []
        self.unchanged = []
        self.done = []
        self.rebuild = []
        self.index_rows = []
        self.index_path = self.destination / "search.index"
        self.history_keys = {}
        db = snapshot(self.source)
        names = {r["id"]: r["name"] for r in db["tags"]}
        require(all(isinstance(name, str) and name.strip() for name in names.values()), "舊標籤名稱無效")
        tagged = defaultdict(list)
        for row in db["item_tags"]:
            tagged[row["item_id"]].append(names[row["tag_id"]])
        require(set(tagged) <= {r["id"] for r in db["items"]}, "舊標籤關聯指向不存在的項目")

        self.local_tags(names)
        existing = load(self.destination / "rules.json")
        rules, mapped = merge_rules(db, existing)
        self.propose(self.destination / "rules.json", existing, rules)
        bindings = {r["folder_item_id"]: preset(r, mapped) for r in db["folder_rule_presets"]}
        assigned = {}
        grouped = defaultdict(list)
        paths = set()
        for row in db["items"]:
            path = Path(row["path"])
            if not path.is_absolute() or ".." in path.parts or any(
                    p.lower() == ".ctp" for p in path.parts):
                self.issue(path, "路徑無效或位於保留目錄")
                continue
            require(key(path) not in paths, f"路徑重複 {path}")
            paths.add(key(path))
            require(row["item_type"] in ("file", "folder"), f"項目類型無效 {path}")
            folder = row["item_type"] == "folder"
            if folder and row["id"] in bindings:
                assigned[path] = bindings[row["id"]]
            if self.roots and not any(path.is_relative_to(root) for root in self.roots):
                continue
            grouped[path if folder else path.parent].append((path, row))

        previous = load(self.destination / "history.json")
        require(previous is None or isinstance(previous, dict), "history.json 格式不符")
        history = dict(previous) if previous is not None else {}
        for directory, members in grouped.items():
            try:
                self.directory(directory, members, assigned, tagged, history)
            except (OSError, ValueError) as exc:
                self.issue(directory, exc)
        self.propose(self.destination / "history.json", previous, history)
        if not plain(self.index_path):
            # If a prior local library has lost its index this cannot restore
            # unrelated folders. Explicitly report incomplete search coverage.
            partial = bool(self.errors or self.roots or self.had_local_tags)
            self.propose(self.index_path, None,
                         dict(version=1, partial=partial, rows=self.index_rows))

    def local_tags(self, names):
        previous = load(self.destination / "tags.json")
        self.had_local_tags = bool(previous)
        require(previous is None or isinstance(previous, list), "tags.json 格式不符")
        tags = list(previous or [])
        known = {t["name"] for t in tags}
        ids = {t["id"] for t in tags}
        require(len(tags) == len(known) == len(ids), "本機標籤重複")
        next_id = max(ids | set(names) | {0}) + 1
        for old_id, name in sorted(names.items()):
            if name in known:
                continue
            identifier = old_id
            if old_id in ids or old_id < 1:
                identifier = next_id
                next_id += 1
            require(identifier <= MAX_ID, "標籤 ID 超出可用範圍")
            known.add(name)
            ids.add(identifier)
            tags.append(dict(id=identifier, name=name))
        self.propose(self.destination / "tags.json", previous, tags)
        path = self.destination / "legacy-tags.json"
        old = load(path)
        require(old is None or isinstance(old, dict), "legacy-tags.json 格式不符")
        lookup = dict(old) if old is not None else {}
        for identifier, name in names.items():
            previous_name = lookup.setdefault(str(identifier), name)
            require(previous_name == name, f"舊版標籤對照表衝突 {identifier}")
        self.propose(path, old, lookup)

    def propose(self, path, before, after, folder=None):
        if before == after:
            self.unchanged.append(str(path))
            if folder is not None:
                self.rebuild.append(str(folder))
        else:
            self.writes.append(Write(path, before, after, folder))

    def issue(self, path, reason):
        self.errors.append(dict(path=str(path), reason=str(reason)))

    def directory(self, directory, members, assigned, tagged, history):
        binding = assigned.get(directory)
        inherited = next((assigned[p] for p in directory.parents if p in assigned), None)
        enabled = binding is not None or bool(inherited and inherited["applyToSubfolders"])
        doc = dict(version=1, folder=entry({}, []), files={}, preset=binding, evaluated=[])
        counts = {}
        for path, row in members:
            folder = row["item_type"] == "folder"
            record = entry(row, tagged[row["id"]])
            count = row.get("open_count") or 0
            if not (meaningful(record) or count or (enabled and not folder)):
                continue
            require(plain(path, folder), f"找不到項目或未連線 {path}")
            if not folder:
                require(valid_name(path.name), f"無效檔名 {path.name}")
                if enabled:
                    doc["evaluated"].append(path.name)
            if meaningful(record):
                if folder:
                    doc["folder"] = record
                else:
                    doc["files"][path.name] = record
            if count > 0:
                counts[key(path)] = count

        if binding or doc["evaluated"] or doc["files"] or meaningful(doc["folder"]):
            check_ctp(directory)
            doc["evaluated"].sort()
            target = directory / ".ctp" / "metadata.json"
            previous = load(target)
            require(previous is None or previous == doc, f"既有資料不同，保留 {target}")
            self.propose(target, previous, doc, directory)
            if meaningful(doc["folder"]):
                self.index_rows.append(dict(path=str(directory), folder=True, entry=doc["folder"]))
            for name, item in doc["files"].items():
                self.index_rows.append(dict(path=str(directory / name), folder=False, entry=item))
        for path_key, count in counts.items():
            if history.setdefault(path_key, count) != count:
                self.issue(path_key, "本機開啟次數已變更，保留現值")
        self.history_keys[directory] = list(counts)

    def apply(self):
        failed = set()
        for change in self.writes:
            if failed and change.target == self.destination / "history.json":
                for folder in failed:
                    for path_key in self.history_keys[folder]:
                        if path_key not in (change.before or {}):
                            change.value.pop(path_key, None)
            if failed and change.target == self.index_path:
                self.issue(change.target, "部分目錄寫入失敗，請重試後重建索引")
                continue
            try:
                change.commit()
                self.done.append(str(change.target))
                if change.folder is not None:
                    self.rebuild.append(str(change.folder))
            except (ValueError, OSError) as exc:
                self.issue(change.target, exc)
                if change.folder is None:
                    break  # Do not write bindings when local rule definitions failed.
                failed.add(change.folder)

    def show(self):
        print(f"來源（唯讀） {self.source}\n本機資料 {self.destination}")
        print(f"預計寫入 {len(self.writes)} 份，內容相同 {len(self.unchanged)} 份，問題 {len(self.errors)} 筆")
        for change in self.writes:
            print("新增" if change.before is None else "合併", change.target)
        for issue in self.errors:
            print("略過", issue["path"], issue["reason"])

    def report(self, applied):
        return dict(source=str(self.source), localDir=str(self.destination),
                    roots=list(map(str, self.roots)), applied=applied,
                    planned=[str(w.target) for w in self.writes],
                    written=self.done, unchanged=self.unchanged,
                    issues=self.errors, rebuildDirectories=self.rebuild)


def main(argv=None):
    parser = argparse.ArgumentParser(description="檔案支配者舊版資料移轉工具（預設僅預覽）")
    parser.add_argument("--db", type=Path, help="舊版 comic.db 或其一致性副本")
    parser.add_argument("--local-dir", type=Path, help="本機資料輸出位置，預設為來源庫所在目錄")
    parser.add_argument("--root", type=Path, action="append", help="限制要移轉的目錄，可多次指定")
    parser.add_argument("--report", type=Path, help="另存 JSON 報告，路徑不可已存在")
    parser.add_argument("--apply", action="store_true", help="預覽後互動確認寫入")
    parser.add_argument("--yes", action="store_true", help="與 --apply 合用，表示已確認列出的範圍")
    args = parser.parse_args(argv)
    if args.yes and not args.apply:
        parser.error("--yes 需搭配 --apply")
    try:
        if args.db is None:
            default = Path(os.environ.get("APPDATA", ".")) / APP_ID / "comic.db"
            response = input(f"請先關閉新舊版程式。輸入舊庫路徑，按 Enter 使用 {default}\n> ")
            args.db = Path(response.strip().strip('"')) if response.strip() else default
            args.apply = True
        if args.report:
            require(not os.path.lexists(args.report), "報告已存在，請指定新的檔名")
            require(args.report.parent.is_dir(), "請先建立報告所在目錄")
        plan = Plan(args.db, args.local_dir or args.db.parent, args.root or ())
        plan.show()
        applied = args.apply and (args.yes or input("輸入 YES 寫入以上項目，其他輸入皆取消 > ").strip() == "YES")
        if applied:
            before_errors = len(plan.errors)
            plan.apply()
            for issue in plan.errors[before_errors:]:
                print("未完成", issue["path"], issue["reason"])
            print(f"已寫入 {len(plan.done)} 份，未寫入 {len(plan.writes)-len(plan.done)} 份。")
            if str(plan.index_path) in plan.done:
                print(f"已建立本次移轉的搜尋索引，共 {len(plan.index_rows)} 筆紀錄。")
            elif plan.rebuild:
                print("請於新版開啟下列資料夾或右鍵重建索引")
                for folder in plan.rebuild:
                    print(folder)
        else:
            print("本次未寫入任何移轉資料。")
        if args.report:
            with args.report.open("x", encoding="utf-8") as out:
                json.dump(plan.report(applied), out, ensure_ascii=False, indent=2)
        return 2 if plan.errors else 0
    except (OSError, LookupError, TypeError, ValueError, sqlite3.Error, EOFError) as exc:
        print(f"無法完成移轉：{exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure") and not stream.isatty():
            stream.reconfigure(encoding="utf-8", errors="replace")
    code = main()
    if len(sys.argv) == 1 and sys.stdin.isatty():
        input("按 Enter 結束")
    sys.exit(code)
