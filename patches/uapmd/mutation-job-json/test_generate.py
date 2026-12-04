"""Check both known UAPMD parsers and reject missing or duplicate parsers."""

from pathlib import Path
import unittest

from generate import ORIGINAL, REPLACEMENT, transform


ROOT = Path(__file__).resolve().parents[3]
RUNTIME = ROOT.parent / "uapmd/source/tools/uapmd-app-model/src/UapmdJSRuntime.cpp"


class MutationJobJsonTests(unittest.TestCase):
    def test_active_upstream_source_has_the_fixed_parser_after_transform(self):
        source = RUNTIME.read_text(encoding="utf-8")
        self.assertEqual(transform(source), source.replace(ORIGINAL, REPLACEMENT))

    def test_replaces_only_the_original_parser(self):
        source = f"before\n    {ORIGINAL}\nafter\n"
        converted = transform(source)
        self.assertEqual(converted, f"before\n    {REPLACEMENT}\nafter\n")

    def test_preserves_the_upstream_fix(self):
        source = f"before\n    {REPLACEMENT}\nafter\n"
        self.assertEqual(transform(source), source)

    def test_rejects_missing_or_duplicate_parsers(self):
        for source in ("", ORIGINAL + ORIGINAL, REPLACEMENT + REPLACEMENT, ORIGINAL + REPLACEMENT):
            with self.subTest(source=source), self.assertRaises(ValueError):
                transform(source)


if __name__ == "__main__":
    unittest.main()
