"""Keep the track contexts when the device size changes, layered on master-scope's output."""
from pathlib import Path
import sys

NAME = "device-resize-keeps-buses"
REVISION = "421d850a58356ca24a50588f7e870b13533704ab"
BEGIN = "        // Reconfigure all track contexts with the new buffer size\n"
END = ("                trackCtx->configureMainBus(inputChannels, outputChannels, buffer_size_in_frames);\n"
       "            }\n"
       "        }\n")
NEW = ("        // The contexts keep the engine's block capacity and the plugins' buses. The\n"
       "        // current ones are ring slots: rebuilding them drops every auxiliary bus and\n"
       "        // leaves slots of different capacities, which plugins then write past.\n")


def transform(source):
    for anchor in (BEGIN, END):
        if source.count(anchor) != 1:
            raise ValueError(f"expected exactly one occurrence of {anchor!r}; got {source.count(anchor)}")
    begin, end = source.index(BEGIN), source.index(END) + len(END)
    if end < begin:
        raise ValueError("the rebuild loop ends before it begins")
    return source[:begin] + NEW + source[end:]


def main():
    source, output = map(Path, sys.argv[1:3])
    revision = sys.argv[3] if len(sys.argv) > 3 else "unknown"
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
