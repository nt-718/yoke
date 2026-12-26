"""Regression checks for documentation/schema drift, without modifying the repository."""
from __future__ import annotations

import re
import unittest
from unittest.mock import patch

import validate_package as validation


class DocumentationValidationTests(unittest.TestCase):
    def setUp(self):
        self.db, self.version = validation.runtime_schema()
        self.document = (validation.ROOT / "docs/04-data-and-events.md").read_text()
        self.sources = [p.read_text() for p in sorted((validation.ROOT / "docs/diagrams").glob("er-*.mmd"))]

    def tearDown(self):
        self.db.close()

    def test_current_schema_and_diagrams_match(self):
        tables, relations, columns = validation.check_er_diagrams(self.db, self.document, self.sources)
        self.assertGreater(tables, 24)
        self.assertGreater(relations, 0)
        self.assertGreater(columns, 0)

    def test_unknown_column_is_rejected(self):
        sources = [s.replace("TEXT source_item_id", "TEXT missing_column") for s in self.sources]
        with self.assertRaisesRegex(AssertionError, "Unknown ER column"):
            validation.check_er_diagrams(self.db, self.document, sources)

    def test_removed_relation_is_rejected(self):
        sources = [s.replace("    runs o|..o{ runs : parent_run_id\n", "") for s in self.sources]
        with self.assertRaisesRegex(AssertionError, "relation coverage"):
            validation.check_er_diagrams(self.db, self.document, sources)

    def test_wrong_cardinality_is_rejected(self):
        sources = [s.replace("runs o|..o{ runs : parent_run_id", "runs ||..o{ runs : parent_run_id") for s in self.sources]
        with self.assertRaisesRegex(AssertionError, "cardinality"):
            validation.check_er_diagrams(self.db, self.document, sources)

    def test_wrong_table_count_is_rejected(self):
        with self.assertRaisesRegex(AssertionError, "table count"):
            validation.check_er_diagrams(self.db, re.sub(r"全\d+テーブル", "全1テーブル", self.document), self.sources)

    def test_schema_dependency_is_required(self):
        real_import = __import__

        def missing_schema(name, *args, **kwargs):
            if name == "jsonschema":
                raise ImportError("fixture")
            return real_import(name, *args, **kwargs)

        with patch("builtins.__import__", side_effect=missing_schema):
            with self.assertRaisesRegex(RuntimeError, "validation is required"):
                validation.check_schema([])


if __name__ == "__main__":
    unittest.main()
