from pathlib import Path
import unittest

from generate import OPEN, RELEASE, transform

SOURCE = (Path(__file__).resolve().parents[4] / "uapmd/source/uapmd-engine"
          / "src/devices/MiniAudioIODevice.cpp")


class PlaybackDeviceNameTest(unittest.TestCase):
    def test_upstream_anchors_and_playback_query(self):
        source = SOURCE.read_text(encoding="utf-8")
        patched = transform(source)
        self.assertIn("ma_device_get_name(device, ma_device_type_playback", patched)
        self.assertIn(RELEASE + "\n    if (named_playback_device == this)", patched)
        self.assertIn(OPEN + "\n    named_playback_device = this;", patched)
        for anchor in (OPEN, RELEASE):
            with self.assertRaisesRegex(ValueError, "expected one occurrence"):
                transform(source.replace(anchor, ""))
