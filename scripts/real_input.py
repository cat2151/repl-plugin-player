"""The real mouse and keyboard on the windows of the app that plugin_ui_app.py starts.

Each input first checks that it goes to that app, and fails where another program is in the way.
"""
import ctypes as c
from ctypes import wintypes as w
import time

from plugin_ui_app import *

MOUSE_DOWN, MOUSE_UP, KEY_UP = 0x2, 0x4, 0x2
TOPMOST, NOT_TOPMOST, SWP_NOMOVE = -1, -2, 0x2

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
    at = on_screen(hwnd, point)
    top = root_at(*at)
    if top != user32.GetAncestor(w.HWND(hwnd), 2):
        name = c.create_unicode_buffer(256)
        user32.GetClassNameW(w.HWND(top), name, 256)
        raise AssertionError(f'a window of class {name.value} covers the one to click')
    press_at(app, *at)
    release()


def drag(app, x, y, dx):
    press_at(app, x, y)
    steps = abs(dx) // 8
    for step in range(1, steps + 1):
        user32.SetCursorPos(x + dx * step // steps, y)
        time.sleep(.016)
    release()


def key_down(app, code):
    assert owned(app, user32.GetForegroundWindow()), 'another program is in front'
    user32.keybd_event(code, user32.MapVirtualKeyW(code, 0), 0, 0)


def key_up(code):
    user32.keybd_event(code, user32.MapVirtualKeyW(code, 0), KEY_UP, 0)


def key(app, code, held=.04, after=.3):
    key_down(app, code)
    time.sleep(held)
    key_up(code)
    time.sleep(after)


def raise_(hwnd, *rect):
    """Above the windows of other programs, which may keep the foreground until the first click."""
    moved = 0 if rect else SWP_NOMOVE | SWP_NOSIZE
    user32.SetWindowPos(w.HWND(hwnd), w.HWND(TOPMOST), *(rect or (0, 0, 0, 0)), moved | SWP_NOACTIVATE)


def lower(hwnd):
    """Ends `raise_`: the windows of the app lie over each other as without it."""
    user32.SetWindowPos(w.HWND(hwnd), w.HWND(NOT_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)
