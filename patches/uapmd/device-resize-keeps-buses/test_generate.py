"""Check the anchors against the real upstream source and fail-closed drift detection."""
from pathlib import Path
import unittest
from generate import BEGIN, transform

SOURCE = (Path(__file__).resolve().parents[4] / "uapmd/source/uapmd-engine/src/sequencer/RealtimeSequencer.cpp")


class GenerateTests(unittest.TestCase):
    def test_reconfigure_leaves_the_track_contexts(self):
        patched = transform(SOURCE.read_text(encoding="utf-8"))
        body = patched[patched.index("bool uapmd::RealtimeSequencer::reconfigureAudioDevice("):]
        body = body[:body.index("\n}\n")]
        self.assertNotIn("configureMainBus", body)
        self.assertIn("        buffer_size_in_frames = bufferSize;\n", body)
        self.assertIn("    if (dispatcher->configure(", body)
        self.assertEqual(body.count("{"), body.count("}") + 1)

    def test_upstream_change_or_double_application_fails(self):
        source = SOURCE.read_text(encoding="utf-8")
        for changed in (source.replace(BEGIN, ""), source + BEGIN, transform(source)):
            with self.assertRaises(ValueError):
                transform(changed)


if __name__ == "__main__":
    unittest.main()
