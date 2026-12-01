"""Check the UAPMD and miniaudio anchors used by the WASAPI mute patch."""
from pathlib import Path
import unittest

from generate import (
    INITIAL_OPEN, OPEN_PLAYBACK, RENDER_SERVICE, REROUTE, SERVICE_SETUP,
    patch_device, patch_miniaudio,
)

ROOT = Path(__file__).resolve().parents[3]


class HeadlessStreamMute(unittest.TestCase):
    def test_device_rejects_a_non_wasapi_backend_before_reconfigure(self):
        source = (ROOT / "target/shim/playback-only-device/MiniAudioIODevice.cpp").read_text(encoding="utf-8")
        patched = patch_device(source)
        self.assertIn('#include "miniaudio_wasapi.hpp"', patched)
        self.assertLess(patched.index("context.backend != ma_backend_wasapi"),
                        patched.index("audio.reconfigure(inputId"))
        with self.assertRaises(ValueError):
            patch_device(source.replace(OPEN_PLAYBACK, ""))

    def test_initial_open_and_reroute_share_the_muted_render_service(self):
        cache = (ROOT / "build/CMakeCache.txt").read_text(encoding="utf-8")
        prefix = "CPM_PACKAGE_miniaudio_SOURCE_DIR:INTERNAL="
        directory = next(line[len(prefix):] for line in cache.splitlines() if line.startswith(prefix))
        source = (Path(directory) / "miniaudio.h").read_text(encoding="utf-8")
        patched = patch_miniaudio(source)
        handler = patched[patched.index("repl_stream_mute::mute("):patched.index(RENDER_SERVICE)]
        self.assertIn("ma_result_from_HRESULT(hr)", handler)
        self.assertIn("break;", handler)
        for anchor in (INITIAL_OPEN, REROUTE, SERVICE_SETUP, RENDER_SERVICE):
            with self.subTest(anchor=anchor), self.assertRaises(ValueError):
                patch_miniaudio(source.replace(anchor, ""))


if __name__ == "__main__":
    unittest.main()
