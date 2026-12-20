"""Let the plugin state reload at the end of a track render be skipped from the caller."""
from pathlib import Path
import sys

LOOP = ('        for (auto& [id, state] : session.plugin_states) {\n'
        '            auto* instance = getPluginInstance(id);\n')
SKIP = '            if (repl_render_skip_restore::active)\n                break;\n'


def transform(text):
    if text.count(LOOP) != 1:
        raise ValueError(f'anchor must occur once ({text.count(LOOP)}): {LOOP!r}')
    if 'repl_render_skip_restore' in text:
        raise ValueError('source is already patched')
    header = Path(__file__).with_name('skip_restore.hpp').resolve().as_posix()
    head, tail = LOOP.split('\n', 1)
    return f'#include "{header}"\n' + text.replace(LOOP, head + '\n' + SKIP + tail)


def main():
    source, output = map(Path, sys.argv[1:3])
    revision = sys.argv[3] if len(sys.argv) > 3 else 'unknown'
    try:
        result = transform(source.read_text(encoding='utf-8'))
        output.parent.mkdir(parents=True, exist_ok=True)
        if not output.exists() or output.read_text(encoding='utf-8') != result:
            output.write_text(result, encoding='utf-8')
    except (OSError, ValueError) as error:
        raise SystemExit(f'render-skip-restore: {source}: {error}; upstream {revision}; '
                         f'see {Path(__file__).with_name("integration.md")}') from error


if __name__ == '__main__':
    main()
