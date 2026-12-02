"""Expose the name of the playback endpoint actually opened by MiniAudio."""
from pathlib import Path
import sys

NAME = "playback-device-name"
REVISION = "277aa85468795267d6cf64953af587ea18c7f653"
RELEASE = "    engine_ready_ = false;"
OPEN = "    engine_ready_ = true;"
METADATA = '''
namespace {
    uapmd::AudioIODevice* named_playback_device{};
    std::string playback_name;
}

std::string repl_playback_device::name(uapmd::AudioIODevice* device) {
    return device && device == named_playback_device ? playback_name : std::string{};
}

'''


def transform(source):
    release = "void uapmd::MiniAudioIODevice::releaseEngine() {"
    for anchor in (release, RELEASE, OPEN):
        if source.count(anchor) != 1:
            raise ValueError(f"expected one occurrence of {anchor!r}; got {source.count(anchor)}")
    header = Path(__file__).with_name("device_name.hpp").as_posix()
    source = source.replace(release, f'#include "{header}"\n{METADATA}{release}')
    source = source.replace(RELEASE, RELEASE + '''
    if (named_playback_device == this) {
        named_playback_device = nullptr;
        playback_name.clear();
    }''')
    return source.replace(OPEN, OPEN + '''
    named_playback_device = this;
    char name[MA_MAX_DEVICE_NAME_LENGTH + 1]{};
    playback_name = ma_device_get_name(device, ma_device_type_playback, name, sizeof(name), nullptr)
        == MA_SUCCESS ? name : "";
''')


def main():
    source, output = map(Path, sys.argv[1:3])
    revision = sys.argv[3]
    try:
        patched = transform(source.read_text(encoding="utf-8"))
        output.parent.mkdir(parents=True, exist_ok=True)
        if not output.exists() or output.read_text(encoding="utf-8") != patched:
            output.write_text(patched, encoding="utf-8")
    except (OSError, ValueError) as error:
        sys.exit(f"{NAME}: {source}: {error}; upstream {revision} (validated {REVISION}); "
                 f"see {Path(__file__).with_name('README.md')}")


if __name__ == "__main__":
    main()
