"""Fixtures live only in TemporaryDirectory. Never open the user's AppData."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

import migrate


def database(db: Path, root: Path):
    root.mkdir()
    (root / "漫畫.zip").write_bytes(b"zip")
    (root / "手動移除.zip").write_bytes(b"zip")
    subdir = root / "子目錄"
    subdir.mkdir()
    (subdir / "封面.zip").write_bytes(b"zip")
    with contextlib.closing(sqlite3.connect(db)) as con:
        con.executescript("""
            PRAGMA user_version=1;
            CREATE TABLE items(id INTEGER PRIMARY KEY, path TEXT, item_type TEXT,
                file_size INTEGER, file_modified_at INTEGER, cover_cache_path TEXT,
                fingerprint TEXT, note TEXT, open_count INTEGER, category TEXT);
            CREATE TABLE tags(id INTEGER PRIMARY KEY, name TEXT, color TEXT);
            CREATE TABLE item_tags(item_id INTEGER, tag_id INTEGER, source TEXT);
            INSERT INTO tags VALUES(1,'冒險','#123456'),(2,'未使用',NULL),(3,'全套',NULL);
            INSERT INTO item_tags VALUES(1,3,'direct'),(2,1,'rule');
            CREATE TABLE item_types(id INTEGER PRIMARY KEY, name TEXT, display_name TEXT);
            INSERT INTO item_types VALUES(42,'comic','漫畫');
            CREATE TABLE type_extensions(type_id INTEGER, extension TEXT);
            INSERT INTO type_extensions VALUES(42,'zip');
            CREATE TABLE category_tag_rules(id INTEGER, category_name TEXT, match_type TEXT,
                pattern TEXT, tag_name TEXT);
            INSERT INTO category_tag_rules VALUES(1,'comic','contains','漫畫','讀物');
            CREATE TABLE folder_rule_presets(folder_item_id INTEGER, preset_type_id INTEGER,
                apply_to_files INTEGER, apply_to_subfolders INTEGER, file_extensions TEXT);
            INSERT INTO folder_rule_presets VALUES(1,42,1,1,'zip, cbz');
            CREATE TABLE tag_rules(id INTEGER,name TEXT,match_type TEXT,pattern TEXT,tag_name TEXT);
            INSERT INTO tag_rules VALUES(1,'旅遊','suffix','海邊','旅行');
        """)
        con.executemany("INSERT INTO items VALUES (?,?,?,?,?,?,?,?,?,?)", [
            (1, str(root), "folder", None, None, None, None, "資料夾", 0, None),
            (2, str(root / "漫畫.zip"), "file", 3, 55, "1.png", "sha256:"+"b"*64, "筆記", 4, "default"),
            (3, str(root / "手動移除.zip"), "file", 3, 57, None, None, "", 0, None),
            (4, str(subdir / "封面.zip"), "file", 3, 56, "8.png", "old-hash", "", 0, None),
        ])
        con.commit()


class MigrationTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.root = self.base / "漫畫目錄"
        self.local = self.base / "設定"
        self.db = self.base / "舊版 #1.db"
        self.doc = self.root / ".ctp" / "metadata.json"
        database(self.db, self.root)
        self.digest = hashlib.sha256(self.db.read_bytes()).digest()

    def tearDown(self):
        self.assertEqual(self.digest, hashlib.sha256(self.db.read_bytes()).digest())

    def run_tool(self, *args):
        with contextlib.redirect_stdout(io.StringIO()):
            return migrate.main(["--db", str(self.db), "--local-dir", str(self.local), *map(str, args)])

    def test_preview_then_write_and_retry(self):
        self.assertEqual(self.run_tool(), 0)
        self.assertFalse(self.local.exists())
        self.assertFalse(self.doc.parent.exists())
        report = self.base / "report.json"
        self.assertEqual(self.run_tool("--apply", "--yes", "--report", report), 0)
        self.assertEqual(len(migrate.load(report)["rebuildDirectories"]), 2)
        contents = migrate.load(self.doc)
        self.assertEqual(contents["folder"]["tags"], ["全套"])
        self.assertEqual(contents["folder"]["note"], "資料夾")
        self.assertEqual(contents["files"], {
            "漫畫.zip": dict(tags=["冒險"], note="筆記", cover="1.png", size=3,
                             mtime=55, fingerprint="sha256:"+"b"*64, category=None)})
        self.assertCountEqual(contents["evaluated"], ["漫畫.zip", "手動移除.zip"])
        other = migrate.load(self.root / "子目錄" / ".ctp" / "metadata.json")
        self.assertEqual(other["evaluated"], ["封面.zip"])
        self.assertIsNone(other["files"]["封面.zip"]["fingerprint"])
        self.assertEqual(other["files"]["封面.zip"]["cover"], "8.png")
        tags = migrate.load(self.local / "tags.json")
        self.assertIn({"id": 2, "name": "未使用"}, tags)
        self.assertEqual(migrate.load(self.local / "legacy-tags.json")["1"], "冒險")
        index = migrate.load(self.local / "search.index")
        self.assertFalse(index["partial"])
        self.assertEqual(len(index["rows"]), 3)
        self.assertEqual(len([r for r in index["rows"] if r["entry"]["tags"]]), 2)
        self.assertEqual(index["rows"][0]["path"], str(self.root))
        rules = migrate.load(self.local / "rules.json")
        self.assertEqual(rules["legacy"][0]["tagName"], "旅行")
        self.assertEqual(rules["types"][0]["tagRules"][0], migrate.BRACKETS)
        self.assertEqual(rules["types"][0]["id"], contents["preset"]["presetTypeId"])
        self.assertEqual(contents["preset"]["fileExtensions"], ["zip", "cbz"])
        self.assertLess(contents["preset"]["presetTypeId"], 2**53)
        if os.name == "nt":
            self.assertTrue(self.doc.parent.stat().st_file_attributes & 2)
        second = migrate.Plan(self.db, self.local)
        self.assertEqual(second.errors, [])
        self.assertEqual(second.writes, [])
        self.assertEqual(migrate.load(self.local / "history.json"),
                         {migrate.key(self.root / "漫畫.zip"): 4})

    def test_conflict_or_broken_json_skips_only_that_folder(self):
        self.doc.parent.mkdir()
        self.doc.write_bytes(b'{"version":5}')
        self.assertEqual(self.run_tool("--apply", "--yes"), 2)
        self.assertEqual(self.doc.read_bytes(), b'{"version":5}')
        self.assertTrue((self.root / "子目錄" / ".ctp" / "metadata.json").is_file())
        self.doc.write_bytes(b"invalid")
        self.assertEqual(self.run_tool("--apply", "--yes"), 2)
        self.assertEqual(self.doc.read_bytes(), b"invalid")

    def test_partial_offline_directory_then_restore(self):
        original = self.root / "子目錄"
        moved = self.base / "moved"
        original.rename(moved)
        self.assertEqual(self.run_tool("--apply", "--yes"), 2)
        self.assertTrue(self.doc.exists())
        moved.rename(original)
        self.assertEqual(self.run_tool("--apply", "--yes"), 0)
        self.assertTrue((original / ".ctp" / "metadata.json").is_file())

    def test_interruption_and_retry(self):
        first = migrate.Plan(self.db, self.local)
        first.writes[0].commit()
        first.writes[1].commit()
        self.assertFalse(self.doc.exists())
        self.assertEqual(self.run_tool("--apply", "--yes"), 0)
        self.assertEqual(migrate.Plan(self.db, self.local).writes, [])

    def test_destination_changed_after_preview(self):
        first = migrate.Plan(self.db, self.local)
        self.doc.parent.mkdir()
        self.doc.write_bytes(b'{"version":1}')
        first.apply()
        self.assertTrue(first.errors)
        self.assertEqual(self.doc.read_bytes(), b'{"version":1}')
        self.assertFalse(list(self.doc.parent.glob(".ctp-tmp-*")))

    def test_id_collision_and_existing_history(self):
        self.local.mkdir()
        (self.local / "tags.json").write_text('[{"id":1,"name":"keep"}]', encoding="utf-8")
        history = {migrate.key(self.root / "漫畫.zip"): 11}
        (self.local / "history.json").write_text(json.dumps(history), encoding="utf-8")
        self.assertEqual(self.run_tool("--apply", "--yes"), 2)
        tags = migrate.load(self.local / "tags.json")
        self.assertEqual(tags[0], {"id": 1, "name": "keep"})
        self.assertEqual(len(set(t["id"] for t in tags)), 4)
        self.assertEqual(migrate.load(self.local / "history.json"), history)

    def test_app_first_preserves_existing_rules_index_and_ids(self):
        self.local.mkdir()
        existing = dict(id=55, name="comic", icon="📚", displayName="漫畫", color=None,
                        example="", isBuiltin=True, extensions=["zip"], tagRules=[migrate.BRACKETS])
        (self.local / "rules.json").write_text(json.dumps(dict(types=[existing], legacy=[])))
        tags = [dict(id=1, name="預先建立"), dict(id=5678, name="冒險")]
        (self.local / "tags.json").write_text(json.dumps(tags))
        previous = b'{"version":1,"partial":false,"rows":[]}'
        (self.local / "search.index").write_bytes(previous)
        self.assertEqual(self.run_tool("--apply", "--yes"), 0)
        self.assertEqual((self.local / "search.index").read_bytes(), previous)
        lookup = migrate.load(self.local / "legacy-tags.json")
        current = {row["name"]: row["id"] for row in migrate.load(self.local / "tags.json")}
        self.assertEqual(current[lookup["1"]], 5678)
        self.assertEqual(current["預先建立"], 1)
        rules = migrate.load(self.local / "rules.json")["types"]
        self.assertEqual(rules[0], existing)
        self.assertEqual(migrate.load(self.doc)["preset"]["presetTypeId"], rules[1]["id"])
        self.assertEqual(migrate.Plan(self.db, self.local).writes, [])

    def test_cancel_scope_and_write_error(self):
        with patch("builtins.input", return_value="NO"):
            self.assertEqual(self.run_tool("--apply"), 0)
        self.assertFalse(self.local.exists())
        with patch("migrate.os.replace", side_effect=PermissionError("唯讀")):
            self.assertEqual(self.run_tool("--apply", "--yes"), 2)
        self.assertFalse(self.doc.exists())
        self.assertEqual(self.run_tool("--apply", "--yes", "--root", self.root / "子目錄"), 0)
        self.assertFalse(self.doc.exists())
        self.assertTrue((self.root / "子目錄" / ".ctp" / "metadata.json").is_file())


if __name__ == "__main__":
    unittest.main()
