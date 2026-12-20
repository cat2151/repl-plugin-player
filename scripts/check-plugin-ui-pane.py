"""Check plug-in editors as panes of the real app, with Surge XT's editor and a loop.

flow: the snippets that show an instrument's and an effect's editor, both docked into one row of
    tabs: each tab shows its own editor only, always the same window, and the loop keeps playing.
tabs: the editor opens in a window of its own, also after that was closed, the window's button
    docks it, another tab hides it and its own tab shows the same window again, while the loop
    keeps playing. The keys typed into the editor go back to the app's window when it is clicked
    or the editor is hidden.
places: the docked editor keeps its place on a monitor of another scale and after minimizing.
ends: the instance or the project of an editor ends in a window of its own, in a shown tab and in
    a hidden one.
Each closes the app with the editor somewhere else.

Neither the mouse, the keyboard, the clipboard nor the foreground is used. The windows do appear
on the screen, so it runs only from 23:00 to 07:15. The loop's track has volume 0.

Usage: python scripts/check-plugin-ui-pane.py [flow | tabs | places | ends]
"""
import ctypes as c
from ctypes import wintypes as w
import json
import time

from plugin_ui_app import *

# In the main window, on its top bar.
BAR = 400, 8


def monitors():
    """(left, top, scale) of each."""
    found = []

    @MonitorVisitor
    def visit(monitor, _, rect, __):
        dpi = w.UINT(), w.UINT()
        c.windll.shcore.GetDpiForMonitor(w.HANDLE(monitor), 0, c.byref(dpi[0]), c.byref(dpi[1]))
        found.append((rect.contents.left, rect.contents.top, dpi[0].value / 96))
        return True

    user32.EnumDisplayMonitors(None, None, visit, 0)
    return found



def flow(app):
    main = app.window(MAIN)
    played, editors = [], {}

    def snippet(name):
        app.press(main, NEIGHBOUR)
        # Silent before its loop starts.
        code = (ROOT / f'snippets/builtin/{name}.js').read_text(encoding='utf-8')
        app.run(main, '// %% silence\nrepl.track.setVolume(0, 0);\n' + code)

    def open_docked(title):
        own = app.wait(f'the window of {title}', lambda: app.window(title), 60)
        container, = app.wait('the editor in its window', lambda: windows(own, CONTAINER_CLASS))
        dock(app, main, own, container, title)
        editors[title] = container
        only(title)

    def only(title):
        shown = [container for name, container in editors.items() if name == title]
        app.wait(f'only {title}', lambda: [h for h in windows(main, CONTAINER_CLASS) if visible(h)] == shown)
        time.sleep(1)
        assert sorted(windows(main, CONTAINER_CLASS)) == sorted(editors.values()), f'{title}: other containers'
        assert [h for h in editors.values() if visible(h)] == shown, title
        played.append(app.playback())
        print(f'{title}: {played[-1]["blocks"]} blocks played', flush=True)

    def playing():
        for before, after in zip(played, played[1:]):
            assert after['dispatcherPlaying'] and after['blocks'] > before['blocks'], (before, after)
        played.clear()

    snippet('try-surge-ui')
    open_docked(EDITOR)
    for title in (NEIGHBOUR, EDITOR):
        app.press(main, title)
        only(title)
    playing()
    # Its reset stops the engine for a moment.
    snippet('try-effect-ui')
    open_docked(EFFECT)
    for title in (EDITOR, EFFECT, NEIGHBOUR, EDITOR, EFFECT):
        app.press(main, title)
        only(title)
    playing()


def tabs(app):
    _, own, container = open_editor(app)
    user32.PostMessageW(w.HWND(own), WM_CLOSE, 0, 0)
    app.wait('the end of the closed window', lambda: not app.window(EDITOR) and not visible(container))
    main, own, container = open_editor(app)
    played = []

    def expect(step, parent, shown):
        app.wait(step, lambda: user32.GetAncestor(container, GA_PARENT) == parent and visible(container) == shown)
        time.sleep(1)
        assert user32.IsWindow(w.HWND(container)) and visible(container) == shown, step
        assert windows(parent, CONTAINER_CLASS) == [container], f'{step}: another container'
        played.append(app.playback())
        print(f'{step}: {"shown" if shown else "hidden"}, {played[-1]["blocks"]} blocks played', flush=True)

    expect('in its own window', own, True)
    dock(app, main, own, container)
    expect('docked', main, True)
    for _ in range(3):
        give_keys(editor_in(container))
        app.press(main, NEIGHBOUR)
        expect('behind another tab', main, False)
        assert keys(main) == main, 'the hidden editor kept the keys'
        app.press(main, EDITOR)
        expect('its tab again', main, True)
    give_keys(editor_in(container))
    app.click(main, BAR)
    app.wait('the keys after a click beside the editor', lambda: keys(main) == main)
    for before, after in zip(played, played[1:]):
        assert after['dispatcherPlaying'] and after['blocks'] > before['blocks'], (before, after)
    assert played[-1]['deadlineMisses'] == played[0]['deadlineMisses'], played


def places(app):
    main, own, container = open_editor(app)
    dock(app, main, own, container)
    time.sleep(1)
    editor, start = editor_in(container), place(main, container)

    def expect(step, scale):
        def there():
            (left, top, *size), (old_left, old_top, *_) = place(main, container), start
            near = max(abs(left - old_left * scale), abs(top - old_top * scale)) <= 2
            return near and visible(container) and [0, 0, *size] == [*place(container, editor)]
        app.wait(lambda: f'{step}: {place(main, container)} after {start}', there)
        time.sleep(1)
        assert there(), f'{step}: {place(main, container)} after {start}'
        print(f'{step}: {place(main, container)}', flush=True)

    def move(x, y):
        user32.SetWindowPos(w.HWND(main), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)

    scale = user32.GetDpiForWindow(w.HWND(main)) / 96
    rect = w.RECT()
    user32.GetWindowRect(w.HWND(main), c.byref(rect))
    others = [monitor for monitor in monitors() if monitor[2] != scale]
    for left, top, other in others[:1]:
        move(left + 60, top + 40)
        app.wait('the other scale', lambda: user32.GetDpiForWindow(w.HWND(main)) == other * 96)
        expect(f'on a monitor of scale {other}', other / scale)
        move(rect.left, rect.top)
        expect(f'back at scale {scale}', 1)
    if not others:
        print(f'SKIP every monitor has the scale {scale}')
    user32.ShowWindow(w.HWND(main), SW_MINIMIZE)
    app.wait('minimized', lambda: user32.IsIconic(w.HWND(main)))
    time.sleep(1)
    user32.ShowWindow(w.HWND(main), SW_SHOWNOACTIVATE)
    expect('restored', 1)
    app.press(main, NEIGHBOUR)
    app.wait('behind another tab', lambda: not visible(container))


def ends(app):
    project = json.dumps(str(app.data / 'editor.uapmdz'))
    load = f'repl.project.load({project});'
    dispose = "uapmd.instance(include('builtin/lib/plugins.js').instrumentOn(0)).dispose();"
    for where in ('in its own window', 'in a shown tab', 'in a hidden tab'):
        for what, code in (('the project', load), ('the instance', dispose)):
            main, own, container = open_editor(app)
            if where != 'in its own window':
                dock(app, main, own, container)
                app.press(main, NEIGHBOUR)
                app.wait('behind another tab', lambda: not visible(container))
            if code is load:
                app.run(main, f'// %% save\nrepl.project.saveArchive({project});\n')
                time.sleep(.5)
            if where == 'in a shown tab':
                app.run_later(main, code)
                app.press(main, EDITOR)
                app.wait('its tab again', lambda: visible(container))
                give_keys(editor_in(container))
            else:
                app.run(main, code)
            app.wait(f'the end of {what} {where}', lambda: not user32.IsWindow(w.HWND(container)))
            app.wait('the end of its window', lambda: not app.window(EDITOR))
            time.sleep(.5)
            assert not windows(main, CONTAINER_CLASS), 'a container is left'
            if where == 'in a shown tab':
                assert keys(main) == main, 'the keys are lost with the editor'
            print(f'the end of {what} {where}', flush=True)
    open_editor(app)


if __name__ == '__main__':
    main(flow, tabs, places, ends)
