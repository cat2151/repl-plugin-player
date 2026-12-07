"""The editing SMF that cat-smf-editor bundles in a .uapmdz: current after load, kept and
still current through a save without edits (which rewrites clips/), stale after a clip edit.

Run after python scripts/build.py. Uses isolated LOCALAPPDATA outside the repo; no playback.
The fixture is written by cat-smf-editor's ignored test `source_fixture_for_repl`.
"""
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import time
import tomllib
from urllib.error import URLError
from urllib.request import urlopen
import zipfile

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / 'tests/fixtures/cat-smf-editor-source.uapmdz'
SINGING_FIXTURE = FIXTURE.with_name('cat-smf-editor-singing.uapmdz')
SOURCE = 'extensions/org.cat2151.cat-smf-editor.source/'


def entries(path):
    with zipfile.ZipFile(path) as archive:
        return {name: archive.read(name) for name in archive.namelist()}


def clips(contents):
    return {name: hashlib.sha256(data).hexdigest() for name, data in contents.items()
            if name.startswith('clips/')}


def voicevox_port(local):
    settings = local / 'cat-smf-editor/settings.toml'
    if settings.is_file():
        return tomllib.loads(settings.read_text(encoding='utf-8')).get('voicevox_port', 50021)
    return 50021


def engine_running(port):
    try:
        with urlopen(f'http://127.0.0.1:{port}/version', timeout=2) as response:
            return isinstance(json.load(response), str)
    except (OSError, URLError, ValueError):
        return False


def wait_for_audio(session, cells):
    deadline = time.monotonic() + 65
    while time.monotonic() < deadline:
        if clips := session.evaluate(cells['audio clips']):
            return clips
        time.sleep(0.2)
    raise AssertionError('No VOICEVOX audio clip appeared')


def check_singing(session, cells, at, local, engine):
    def audio():
        return session.evaluate(cells['audio clips'])

    def source():
        return session.evaluate(cells['source'])

    singing = local / 'singing.uapmdz'
    shutil.copy2(SINGING_FIXTURE, singing)
    at(singing, 'load')
    loaded = source()
    assert loaded['status'] == 'current', loaded
    assert loaded['source_track_count'] == 1, loaded
    singer, = loaded['singers']
    assert (singer['track'], singer['character'], singer['style']) == (1, 'ずんだもん', 'ノーマル'), singer
    assert [(note['key'], note['lyric']) for note in singer['notes'] if note['key'] is not None] == [
        (60, 'ず'), (62, 'ん'), (60, 'ず'), (62, 'ん')
    ], singer
    if engine:
        rate = session.evaluate(cells['sample rate'])
        clip = {'track': 1, 'position': 0, 'duration': round((484 - 15) * 256 * rate / 24000)}
        actual = wait_for_audio(session, cells)
        assert actual == [clip], actual
        assert abs(clip['duration'] - 5 * rate) <= 256 * rate / 24000, clip
        print('   VOICEVOX clip:', actual)
    else:
        print('   SKIP: VOICEVOX did not respond')
    assert source() == loaded
    resaved = local / 'singing-saved.uapmdz'
    at(resaved, 'save')
    at(resaved, 'load')
    assert source() == loaded
    if engine:
        # The saved WAV is reused; leave enough scheduler ticks for deduplication.
        deadline = time.monotonic() + 1
        while time.monotonic() < deadline:
            assert audio() == [clip]
            time.sleep(0.1)


def main():
    session_type = runpy.run_path(str(ROOT / 'scripts/cli-test.py'))['Session']
    cells = {}
    for cell in (ROOT / 'tests/e2e/smf-source.js').read_text(encoding='utf-8').split('// %% ')[1:]:
        title, code = cell.split('\n', 1)
        cells[title.strip()] = code
    original = entries(FIXTURE)
    smf_sha256 = hashlib.sha256(original[SOURCE + 'source.mid']).hexdigest()
    with tempfile.TemporaryDirectory(prefix='repl-smf-source-') as temporary:
        local = Path(temporary)
        user = local / 'repl-plugin-player'
        real_local = Path(os.environ['LOCALAPPDATA'])
        port = voicevox_port(real_local)
        settings = local / 'cat-smf-editor/settings.toml'
        settings.parent.mkdir()
        settings.write_text(f'voicevox_port = {port}\n', encoding='utf-8')
        cache = real_local / 'repl-plugin-player/uapmd/plugin-list-cache.json'
        if cache.is_file():
            (user / 'uapmd').mkdir(parents=True)
            shutil.copy2(cache, user / 'uapmd' / cache.name)

        def launch(*args, **kwargs):
            return subprocess.Popen(
                [str(ROOT / 'target/release/repl-plugin-player.exe'), '--lang', 'en', *args],
                cwd=ROOT, env=dict(os.environ, LOCALAPPDATA=str(local)),
                text=True, encoding='utf-8', creationflags=subprocess.CREATE_NO_WINDOW, **kwargs)

        session_type.__init__.__globals__['launch'] = launch
        fixture = local / 'fixture.uapmdz'
        shutil.copy2(FIXTURE, fixture)
        saved = local / 'saved.uapmdz'
        edited = local / 'edited.uapmdz'

        session = session_type()
        try:
            def at(path, cell):
                session.evaluate('globalThis.projectPath = ' + json.dumps(str(path)))
                return session.evaluate(cells[cell])

            assert session.evaluate(cells['source']) == {'status': 'none'}
            at(fixture, 'load')
            loaded = session.evaluate(cells['source'])
            assert loaded['status'] == 'current' and loaded['smf_sha256'] == smf_sha256, loaded
            assert len(loaded['song']['patterns']) == 2, loaded
            print('1. load fixture:', loaded['status'])

            at(saved, 'save')
            resaved = entries(saved)
            kept = {name: resaved.get(name) == original[name]
                    for name in (SOURCE + 'source.mid', SOURCE + 'source.json')}
            print('2. save without edits: source bytes equal', kept)
            print('   clips before', clips(original))
            print('   clips after ', clips(resaved))
            assert all(kept.values()), kept
            at(saved, 'load')
            unedited = session.evaluate(cells['source'])
            print('   load the saved archive:', unedited['status'])
            assert unedited == loaded, unedited

            session.evaluate(cells['edit clip'])
            at(edited, 'save')
            at(edited, 'load')
            stale = session.evaluate(cells['source'])
            assert stale == {'status': 'stale', 'smf_sha256': smf_sha256}, stale
            assert entries(edited)[SOURCE + 'source.mid'] == original[SOURCE + 'source.mid']
            print('3. edit, save, load:', stale['status'])
            assert loaded['singers'] == []
            assert not session.evaluate(cells['audio clips'])
            print('4. singing fixture:')
            engine = engine_running(port)
            check_singing(session, cells, at, local, engine)
            # A singing load followed immediately by another load must leave only the new project.
            session.evaluate('globalThis.singingPath = ' + json.dumps(str(local / 'singing.uapmdz')))
            at(fixture, 'replace singing load')
            assert session.evaluate(cells['source'])['singers'] == []
            assert not session.evaluate(cells['audio clips'])
            at(fixture, 'load')
            if engine:
                snippet = ROOT / 'snippets/builtin/try-sing-zundamon.js'
                session.evaluate(snippet.read_text(encoding='utf-8'))
                wait_for_audio(session, cells)
                deadline = time.monotonic() + 2
                while not session.evaluate(cells['playing']):
                    assert time.monotonic() < deadline, 'The singing snippet did not resume playback'
                    time.sleep(0.05)
                print('5. try-sing-zundamon placed an audio clip')
            events = session.finish()
            if engine:
                task_errors = [event for event in events if event['event'] == 'periodic_script_error']
                assert not task_errors, task_errors
        finally:
            session.kill()
    print('PASS: bundled SMF current after load, kept and current through an unedited save and load, '
          'stale after a clip edit, singing restored when VOICEVOX responds')


if __name__ == '__main__':
    main()
