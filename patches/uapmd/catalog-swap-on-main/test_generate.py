"""Check the anchors in the generated catalog-cache-startup host and the drift guards."""
from pathlib import Path
import runpy

PATCH = Path(__file__).resolve().parent
DIRECTORY = PATCH.parents[2] / 'target' / 'shim' / 'catalog-cache-startup'
module = runpy.run_path(str(PATCH / 'generate.py'))
transform = module['transform']

header, source = ((DIRECTORY / module[name]).read_text(encoding='utf-8') for name in ('HEADER', 'SOURCE'))
before, after = (DIRECTORY / module['HEADER']).as_posix(), 'D:/out/' + module['HEADER']
made_header, made = transform(header, source, before, after)
assert f'#include "{after}"' in made and before not in made
assert made_header.count('replTakeNextCatalog();') == made_header.count('replBuildNextCatalog();') == 1
# A worker leaves the function before it touches the catalog in use.
reload = made[made.index(module['RELOAD']):]
assert reload.index('replBuildNextCatalog();') < reload.index('return;') < reload.index('scanning->catalog().clear()')
# The catalog in use changes only where the main thread takes the next one.
build = made[made.index('::replBuildNextCatalog() {'):made.index('::replTakeNextCatalog() {')]
assert 'scanning->catalog()' not in build
for changed in [(made_header, made), (header, source.replace(module['LISTING'], '')),
                (header, source + source), (header.replace(module['DECLARATION'], ''), source)]:
    try:
        transform(*changed, before, after)
    except ValueError:
        pass
    else:
        raise AssertionError('Changed or already patched source was accepted')
print('PASS catalog-swap-on-main generation and drift guards')
