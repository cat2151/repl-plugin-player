"""Check the active UAPMD source and reject a changed or duplicate parser."""

from pathlib import Path
import unittest

from generate import ORIGINAL, REPLACEMENT, transform


ROOT = Path(__file__).resolve().parents[3]
RUNTIME = ROOT.parent / "uapmd/source/tools/uapmd-app-model/src/UapmdJSRuntime.cpp"


class MutationJobJsonTests(unittest.TestCase):
    def test_replaces_only_the_upstream_job_result_parser(self):
        source = RUNTIME.read_text(encoding="utf-8")
        converted = transform(source)
        self.assertEqual(converted.replace(REPLACEMENT, ORIGINAL), source)

    def test_rejects_ambiguous_or_already_updated_source(self):
        for source in ("", ORIGINAL + ORIGINAL, REPLACEMENT):
            with self.subTest(source=source), self.assertRaises(ValueError):
                transform(source)


if __name__ == "__main__":
    unittest.main()
