"""Check plug-in editors as panes of the real app with the real mouse and keyboard.

typing: keys go to the JavaScript pane after a click there, and to the editor after a click there,
    with the editor in a window of its own and docked beside the pane.
moving: the docked editor stays in its place while the title bar is dragged, and a window of the app
    stays above the editor whichever of them is clicked.
resizing: the pane follows an editor that its own menu makes smaller and larger.

Takes the mouse, the keyboard and the foreground for about half a minute, only from 23:00 to 07:15.
Where another program keeps the pointer or the foreground, it stops before any input.

Usage: python scripts/check-plugin-ui-input.py [typing | moving | resizing]
"""
import ctypes as c
from ctypes import wintypes as w
import threading
import time

from plugin_ui_app import *

LAYOUT = "repl.ui.replaceLayout({row:[{view:'editor', width:1}, {view:'console', width:3}]});"
MOUSE_DOWN, MOUSE_UP, KEY_UP = 0x2, 0x4, 0x2
VK_DOWN, VK_RETURN, VK_Z = 0x28, 0x0D, 0x5A
TOPMOST, SWP_NOMOVE = -1, 0x2
# In the main window: the text of the JavaScript pane, and its title bar from its top left.
TEXT, TITLE_BAR = (200, 400), (700, 12)
# In Surge XT's editor: plain background and the button of its zoom menu.
PLAIN, ZOOM = (1030, 400), (714, 60)

user32.WindowFromPoint.argtypes = [w.POINT]
user32.WindowFromPoint.restype = user32.GetForegroundWindow.restype = w.HWND


def on_screen(hwnd, point):
    corner = w.POINT(*point)
    user32.ClientToScreen(w.HWND(hwnd), c.byref(corner))
    return corner.x, corner.y


def owned(app, hwnd):
    owner = w.DWORD()
    user32.GetWindowThreadProcessId(w.HWND(hwnd), c.byref(owner))
    return owner.value == app.process.pid


def root_at(x, y):
    return user32.GetAncestor(user32.WindowFromPoint(w.POINT(x, y)), 2)


def glide(x, y):
    """In steps: winit takes no press right after a jump of the pointer."""
    start = w.POINT()
    user32.GetCursorPos(c.byref(start))
    for step in range(1, 13):
        at = start.x + (x - start.x) * step // 12, start.y + (y - start.y) * step // 12
        assert user32.SetCursorPos(*at), 'another program keeps the pointer'
        time.sleep(.012)
    for near in (3, 2, 1, 0):
        user32.SetCursorPos(x + near, y)
        time.sleep(.02)


def press_at(app, x, y):
    glide(x, y)
    time.sleep(.1)
    assert owned(app, user32.WindowFromPoint(w.POINT(x, y))), 'another program covers the app'
    user32.mouse_event(MOUSE_DOWN, 0, 0, 0, 0)
    time.sleep(.06)


def release():
    user32.mouse_event(MOUSE_UP, 0, 0, 0, 0)
    time.sleep(.3)


def click(app, hwnd, point):
    press_at(app, *on_screen(hwnd, point))
    release()


def drag(app, x, y, dx):
    press_at(app, x, y)
    steps = abs(dx) // 8
    for step in range(1, steps + 1):
        user32.SetCursorPos(x + dx * step // steps, y)
        time.sleep(.016)
    release()


def key(app, code):
    assert owned(app, user32.GetForegroundWindow()), 'another program is in front'
    user32.keybd_event(code, 0, 0, 0)
    time.sleep(.04)
    user32.keybd_event(code, 0, KEY_UP, 0)
    time.sleep(.3)


def raise_(hwnd, *rect):
    """Above the windows of other programs, which may keep the foreground until the first click."""
    moved = 0 if rect else SWP_NOMOVE | SWP_NOSIZE
    user32.SetWindowPos(w.HWND(hwnd), w.HWND(TOPMOST), *(rect or (0, 0, 0, 0)), moved | SWP_NOACTIVATE)


def open_beside(app):
    """The editor in its own window; docked, it will lie beside the JavaScript pane."""
    main = app.window(MAIN)
    raise_(main, 60, 40, 1800, 950)
    app.run(main, LAYOUT)
    time.sleep(.5)
    main, own, container = open_editor(app)
    raise_(own, 660, 80, 1190, 830)
    time.sleep(.5)
    return main, own, container


def dock_by_hand(app, main, own, container):
    # The button docks into the row of tabs clicked last.
    app.press(main, 'Console')
    click(app, own, DOCK)
    app.wait('docked', lambda: user32.GetAncestor(container, GA_PARENT) == main and visible(container))
    app.wait('the keys of the main window', lambda: keys(main) == main)
    time.sleep(.5)


def typing(app):
    main, own, container = open_beside(app)

    def check(where):
        for _ in range(2):
            click(app, main, TEXT)
            assert keys(main) == main, f'{where}: the keys stay away from the JavaScript pane'
            before = app.text(main)
            key(app, VK_Z)
            assert len(app.text(main)) == len(before) + 1, f'{where}: nothing typed'
            before = app.text(main)
            click(app, container, PLAIN)
            assert user32.IsChild(w.HWND(container), w.HWND(keys(main))), f'{where}: no keys for the editor'
            key(app, VK_Z)
            assert app.text(main) == before, f'{where}: typed into both'
        print(f'{where}: typed into the pane clicked last', flush=True)

    check('in its own window')
    dock_by_hand(app, main, own, container)
    check('docked')


def moving(app):
    main, own, container = open_beside(app)
    dock_by_hand(app, main, own, container)
    home, distances, done = place(main, container), [], threading.Event()

    def watch():
        while not done.is_set():
            before = on_screen(main, (0, 0))
            now = place(main, container)
            if before == on_screen(main, (0, 0)):
                distances.append(max(abs(now[0] - home[0]), abs(now[1] - home[1])))
            time.sleep(.001)

    watcher = threading.Thread(target=watch)
    watcher.start()
    start = w.RECT()
    user32.GetWindowRect(w.HWND(main), c.byref(start))
    x, y = start.left + TITLE_BAR[0], start.top + TITLE_BAR[1]
    try:
        drag(app, x, y, 240)
        moved = w.RECT()
        user32.GetWindowRect(w.HWND(main), c.byref(moved))
        drag(app, x + 240, y, -240)
    finally:
        done.set()
        watcher.join()
    assert moved.left - start.left > 200, 'the window did not follow its title bar'
    assert max(distances) == 0, f'{max(distances)} pixels away'
    print(f'moved by {moved.left - start.left} pixels: in its place {len(distances)} times', flush=True)

    app.run(main, "repl.ui.show({id:'above', title:'Above', widgets:[{type:'label', id:'l', label:'above'}]});")
    above = app.wait('a window of the app', lambda: app.window('Above'))
    left, top = on_screen(container, (0, 0))
    raise_(above, left + 100, top + 100, 400, 250)
    time.sleep(.5)
    overlap = left + 300, top + 250
    for hwnd, point in ((above, (200, 150)), (container, PLAIN), (main, TEXT), (above, (200, 150))):
        click(app, hwnd, point)
        assert root_at(*overlap) == above, 'the editor covers a window above it'
    print('a window of the app stays above the editor', flush=True)


def resizing(app):
    main, own, container = open_beside(app)
    dock_by_hand(app, main, own, container)
    editor, home = editor_in(container), place(main, container)

    def menu():
        # The menu's shadows are windows of the same class.
        found = [hwnd for hwnd in app.windows() if text(hwnd, user32.GetClassNameW).startswith('JUCE_')]
        return max(found, key=lambda hwnd: place(hwnd, hwnd)[2] * place(hwnd, hwnd)[3], default=None)

    def zoom(percent, item):
        click(app, container, [round(at * place(main, container)[2] / home[2]) for at in ZOOM])
        click(app, app.wait('the zoom menu', menu), item)
        size = [round(side * percent / 125) for side in home[2:]]

        def followed():
            left, top, *now = place(main, container)
            inner, clip = w.RECT(), w.RECT()
            user32.GetClientRect(w.HWND(main), c.byref(inner))
            user32.GetWindowRgnBox(w.HWND(container), c.byref(clip))
            # Beside the editor, or a scroll bar, the pane ends at the window's edge.
            room = [inner.right - left, inner.bottom - top]
            seen = [clip.right, clip.bottom]
            fits = all(abs(a - b) <= 2 for a, b in zip(now, size)) and [0, 0, *now] == [*place(container, editor)]
            return fits and (left, top) == home[:2] and all(
                min(side, space) - 24 <= part <= min(side, space) for side, space, part in zip(now, room, seen)) and seen
        seen = app.wait(lambda: f'{percent}%: {place(main, container)} after {home}', followed)
        time.sleep(.5)
        assert followed(), f'{percent}%: {place(main, container)} after {home}'
        print(f'{percent}%: {place(main, container)[2:]}, shown up to {seen}', flush=True)

    zoom(100, (65, 49))
    zoom(150, (65, 95))
    zoom(200, (65, 141))
    zoom(125, (65, 72))


if __name__ == '__main__':
    main(typing, moving, resizing)
