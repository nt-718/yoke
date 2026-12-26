"""標準スキル doc-writing の下書きの検査（DEC-20261226-default-doc-skill）。"""
import importlib.util
import pathlib
import unittest

ASSETS = pathlib.Path(__file__).resolve().parents[2] / "crates/yoke-core/assets"
SPEC = importlib.util.spec_from_file_location("check_draft", ASSETS / "doc-writing-skill/scripts/check_draft.py")
check_draft = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(check_draft)


class CheckDraftTest(unittest.TestCase):
    def messages(self, text, **options):
        return [message for _, message in check_draft.check(text, **options)]

    def test_finds_blanks_notes_and_empty_sections_in_the_language_of_the_draft(self):
        self.assertEqual(
            self.messages("# 題\n\n## 変更\n\n## Verification\n\n- <結果> <!-- 任意 -->\n", english_headings=True),
            ["中身のない節: 変更", "見出しが日本語（リポジトリの決まりなら可）: 変更", "埋めていない欄: <結果>", "注記が残っている"],
        )
        self.assertEqual(
            self.messages("## Changes\n\n- <A main change, as users see it>\n\n## Related\n\n- Closes #<number>\n"),
            ["Unfilled blank: <A main change, as users see it>", "Unfilled blank: <number>"],
        )

    def test_accepts_code_links_and_html(self):
        text = "# T\n\n<details open>\n<img src=\"a.png\" width=10>\n<https://example.com/a>\n</details>\n\nUse `<name>`.\n\n```bash\nrun <name>\n```\n"
        self.assertEqual(self.messages(text), [])
        self.assertEqual(self.messages("## 変更\n\n本文\n"), [])

    def test_every_template_has_the_same_blanks_in_both_languages(self):
        templates = sorted((ASSETS / "doc-writing-skill/templates").iterdir())
        self.assertEqual(len(templates), 15)
        for path in templates:
            english = ASSETS / "doc-writing-skill.en/templates" / path.name
            count = lambda p: sum(m.startswith(("埋めて", "Unfilled")) for m in self.messages(p.read_text(encoding="utf-8")))
            self.assertGreater(count(path), 0, path.name)
            self.assertEqual(count(path), count(english), path.name)


if __name__ == "__main__":
    unittest.main()
