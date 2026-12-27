"""Check Ctrl+Tab and the layout presets in the windows of the real app with the real keyboard.

tabs: with the editor and the console in one group of tabs, Ctrl+Tab and Ctrl+Shift+Tab show the
    other tab and come back to the caret, and no tab character gets into the text.
presets: the list opened from the Snippets window shows each preset in the main window, Escape
    restores the layout, Enter keeps the preset also after a restart, and the main window stays
    where it is, at its size.
maximized: previews, Escape and Enter leave a maximized main window maximized.

The presets are those of layout-presets.toml, whatever they are. The layout files of the user are
compared before and after. Takes the keyboard and the foreground for about a minute, only from
23:00 to 07:15.

Usage: python scripts/check-layout-keys.py [tabs | presets | maximized]
"""
import hashlib
import tomllib

from plugin_ui_app import *
from real_input import *

VK = {'Tab': 0x09, 'Enter': 0x0D, 'Shift': 0x10, 'Ctrl': 0x11, 'Escape': 0x1B, 'End': 0x23, 'Down': 0x28}
SW_MAXIMIZE = 3
PLACE = 60, 40, 1500, 950
TEXTS = tomllib.loads((ROOT / 'locales/en.toml').read_text(encoding='utf-8'))
PICKER, SNIPPET = TEXTS['layout_preset_title'], TEXTS['name_try_layout_preset']
PRESETS = tomllib.loads((ROOT / 'layout-presets.toml').read_text(encoding='utf-8'))['preset']
# The tabs of these views in the main window, by name.
TABS = {'editor': NEIGHBOUR, 'console': 'Console'}
LAYOUT = "repl.ui.replaceLayout({tabs:[{view:'editor', active:true}, {view:'console'}]});"
USER = Path(os.environ['LOCALAPPDATA']) / 'repl-plugin-player'

user32.IsZoomed.argtypes = [w.HWND]


def tap(app, *names):
    """The keys `names` together, the last one held the shortest."""
    codes = [VK.get(name) or ord(name) for name in names]
    for code in codes:
        key_down(app, code)
        time.sleep(.03)
    for code in reversed(codes):
        key_up(code)
        time.sleep(.03)
    time.sleep(.2)


def type_(app, letters):
    for letter in letters.upper():
        tap(app, letter)


def saved(app):
    """The layout file, which the app writes within a second of a change."""
    return (app.data / 'layout-auto.toml').read_text(encoding='utf-8')


def nodes(node):
    yield node
    for kind in ('row', 'column', 'tabs', 'grid'):
        for child in node.get(kind, []):
            yield from nodes(child)


def views(root):
    return sorted((node['view'], node.get('instance', '')) for node in nodes(root) if 'view' in node)


def front(app):
    """The view of the tab in front, of a layout that is one group of tabs."""
    return next(tab['view'] for tab in tomllib.loads(saved(app))['root']['tabs'] if tab.get('active'))


def shown(app, main):
    """Which of `TABS` the main window has."""
    return {view for view, name in TABS.items() if 'done' in app.ask(hwnd=main, name=name, where=True)}


def rect(hwnd):
    found = w.RECT()
    user32.GetWindowRect(w.HWND(hwnd), c.byref(found))
    return found.left, found.top, found.right, found.bottom


def begin(app):
    """The main window in front with `LAYOUT` and the caret at the end of the editor's text."""
    main = app.window(MAIN)
    raise_(main, *PLACE)
    app.run(main, LAYOUT)
    app.wait('the layout', lambda: (app.data / 'layout-auto.toml').is_file()
             and 'tabs' in tomllib.loads(saved(app))['root'])
    focus_editor(app, main)
    lower(main)
    return main


def focus_editor(app, main):
    left, top, width, height = app.automate(hwnd=main, where=True)['at']
    press_at(app, round(left + width / 2), round(top + height / 2))
    release()
    assert user32.GetForegroundWindow() == main, 'the main window is not in front'


def tabs(app):
    main = begin(app)
    tap(app, 'Ctrl', 'End')
    expected = app.text(main)
    for chord, letters in [(('Ctrl', 'Tab'), 'qj'), (('Ctrl', 'Shift', 'Tab'), 'vw')]:
        type_(app, letters)
        expected += letters
        assert app.text(main) == expected, app.text(main)
        tap(app, *chord)
        app.wait('the console in front', lambda: front(app) == 'console')
        tap(app, *chord)
        app.wait('the editor in front', lambda: front(app) == 'editor')
        assert app.text(main) == expected, app.text(main)
    type_(app, 'z')
    assert app.text(main) == expected + 'z', app.text(main)
    assert '\t' not in app.text(main)
    print('Ctrl+Tab and Ctrl+Shift+Tab go to the console and back to the caret', flush=True)


def open_presets(app, main):
    tap(app, 'Ctrl', 'Shift', 'P')
    type_(app, 'PRESET')
    left, top, width, height = app.where(main, SNIPPET)
    press_at(app, round(left + width / 2), round(top + height / 2))
    release()
    picker = app.wait('the list of the presets', lambda: app.window(PICKER))
    app.wait('it in front', lambda: user32.GetForegroundWindow() == picker)
    time.sleep(.8)  # The snippet's cell in the editor and the layout file settle.


def closed(app):
    app.wait('the end of the list', lambda: not app.window(PICKER))
    time.sleep(1.2)  # Longer than the app takes to write a changed layout.


def walk(app, main, same):
    """Down through all presets, each of them on the screen; `same` holds at each."""
    for preset in PRESETS:
        tap(app, 'Down')
        expected = {view for view, _ in views(preset['root'])} & set(TABS)
        app.wait(f'the preset {preset["name"]}', lambda: shown(app, main) == expected)
        assert same(), f'{preset["name"]} moved the main window'


def presets(app):
    main = begin(app)
    place = rect(main)

    def same():
        return rect(main) == place
    open_presets(app, main)
    before = saved(app)
    walk(app, main, same)
    assert saved(app) == before, 'a preview was saved'
    tap(app, 'Escape')
    closed(app)
    assert saved(app) == before and shown(app, main) == set(TABS) and same(), saved(app)
    print(f'Down shows each of the {len(PRESETS)} presets, and Escape restores the layout', flush=True)

    focus_editor(app, main)
    open_presets(app, main)
    walk(app, main, same)
    tap(app, 'Enter')
    closed(app)
    chosen = PRESETS[-1]
    kept = tomllib.loads(saved(app))
    assert views(kept['root']) == views(chosen['root']) and same(), kept
    names = shown(app, main)
    end(app)
    app.kill()

    app.start()
    ready(app)
    main = app.window(MAIN)
    time.sleep(1.5)
    again = tomllib.loads(saved(app))
    assert again['root'] == kept['root'] and shown(app, main) == names, again
    assert again['main'] == kept['main'] and rect(main) == place, (rect(main), place)
    print('Enter keeps the preset, also after a restart', flush=True)


def maximized(app):
    main = begin(app)
    user32.ShowWindow(w.HWND(main), SW_MAXIMIZE)
    app.wait('the main window maximized', lambda: user32.IsZoomed(main))
    time.sleep(.5)
    place = rect(main)

    def same():
        return user32.IsZoomed(main) and rect(main) == place
    for leave in ['Escape', 'Enter']:
        focus_editor(app, main)
        open_presets(app, main)
        walk(app, main, same)
        tap(app, leave)
        closed(app)
        assert same(), f'{leave} ended the maximized main window'
    print('the main window stays maximized', flush=True)


def user_files():
    files = [USER / 'layout-auto.toml', USER / 'status.json', *sorted((USER / 'layouts').glob('*'))]
    return {path.name: hashlib.sha256(path.read_bytes()).hexdigest() for path in files if path.is_file()}


if __name__ == '__main__':
    untouched = user_files()
    try:
        main(tabs, presets, maximized, limit=150, layout_auto=True)
    finally:
        assert user_files() == untouched, 'the layout files of the user changed'
