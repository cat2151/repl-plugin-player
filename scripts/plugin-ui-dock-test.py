"""Docked plugin editors: created without showing a window, moved between parent windows, and
ended wherever they are by their instance, another project or the session.

Run after cargo build --release. Every parent window stays hidden, so nothing appears on
the screen; visibility is read from the window's own style, because IsWindowVisible is false
below a hidden parent. Never starts audio.
"""
import ctypes as c
from ctypes import wintypes as w
import json

from plugin_ui_host import Host, report, run, user32, windows

GWL_STYLE, GA_ROOT = -16, 2
WS_VISIBLE, WS_CHILD, WS_POPUP = 0x10000000, 0x40000000, 0x80000000
WS_OVERLAPPEDWINDOW, WS_CLIPCHILDREN = 0x00CF0000, 0x02000000
WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE = 0x80, 0x08000000
SW_HIDE, SW_SHOWNA = 0, 8
SWP_NOZORDER, SWP_NOACTIVATE, SWP_FRAMECHANGED = 0x4, 0x10, 0x20
EVENT_OBJECT_SHOW = 0x8002
WinEventProc = c.WINFUNCTYPE(None, w.HANDLE, w.DWORD, w.HWND, w.LONG, w.LONG, w.DWORD, w.DWORD)

user32.GetWindowLongPtrW.argtypes = [w.HWND, c.c_int]
user32.GetWindowLongPtrW.restype = c.c_ssize_t
user32.SetWindowLongPtrW.argtypes = [w.HWND, c.c_int, c.c_ssize_t]
user32.SetWindowLongPtrW.restype = c.c_ssize_t
user32.SetParent.argtypes = [w.HWND, w.HWND]
user32.SetParent.restype = w.HWND
user32.GetAncestor.argtypes = [w.HWND, w.UINT]
user32.GetAncestor.restype = w.HWND
user32.GetFocus.restype = w.HWND
user32.SetFocus.argtypes = [w.HWND]
user32.ShowWindow.argtypes = [w.HWND, c.c_int]
user32.DestroyWindow.argtypes = [w.HWND]
user32.SetWindowPos.argtypes = [w.HWND, w.HWND, c.c_int, c.c_int, c.c_int, c.c_int, w.UINT]
user32.GetClassNameW.argtypes = [w.HWND, w.LPWSTR, c.c_int]
user32.CreateWindowExW.argtypes = [w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD, c.c_int, c.c_int, c.c_int,
                                   c.c_int, w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID]
user32.CreateWindowExW.restype = w.HWND
user32.SetWinEventHook.argtypes = [w.DWORD, w.DWORD, w.HMODULE, WinEventProc, w.DWORD, w.DWORD, w.DWORD]
user32.SetWinEventHook.restype = w.HANDLE
user32.UnhookWinEvent.argtypes = [w.HANDLE]
user32.SetProcessDpiAwarenessContext.argtypes = [w.HANDLE]

PLUGINS = {'surge': ('CLAP', 'org.surge-synth-team.surge-xt'),
           'dragonfly': ('CLAP', 'michaelwillis.dragonfly.hall')}
# A VST3 plugin claims a UI whenever it has a controller, so only creating one tells.
NO_UI = ('Plugin does not support UI', 'Failed to create plugin UI')


def style(hwnd):
    return user32.GetWindowLongPtrW(hwnd, GWL_STYLE) & 0xFFFFFFFF


def client_size(hwnd):
    rect = w.RECT()
    assert user32.GetClientRect(hwnd, c.byref(rect))
    return rect.right, rect.bottom


def window_size(hwnd):
    rect = w.RECT()
    assert user32.GetWindowRect(hwnd, c.byref(rect))
    return rect.right - rect.left, rect.bottom - rect.top


class Shown:
    """Every window of this process that becomes visible, however briefly.

    Windows raises no event for a child of a hidden parent, so a window listed here really was on
    the desktop.
    """

    def __init__(self):
        self.events = []
        self.callback = WinEventProc(self.record)
        self.hook = user32.SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, self.callback,
                                           c.windll.kernel32.GetCurrentProcessId(), 0, 0)
        assert self.hook, 'SetWinEventHook failed'

    def record(self, _hook, _event, hwnd, object_id, _child, _thread, _time):
        if object_id == 0 and hwnd:
            name = c.create_unicode_buffer(256)
            user32.GetClassNameW(hwnd, name, 256)
            self.events.append((hwnd, name.value, user32.GetAncestor(hwnd, GA_ROOT) == hwnd))

    def check(self, pump):
        """Shows a 1px window outside every monitor for a moment: the hook must report it."""
        probe = user32.CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, 'STATIC', None, WS_POPUP,
                                       -30000, -30000, 1, 1, None, None, None, None)
        user32.ShowWindow(probe, SW_SHOWNA)
        user32.ShowWindow(probe, SW_HIDE)
        pump()
        user32.DestroyWindow(probe)
        assert probe in [hwnd for hwnd, _, _ in self.events], 'The event hook reports nothing'
        self.events = [event for event in self.events if event[0] != probe]

    def top_levels(self):
        return sorted({name for _, name, top in self.events if top})


def move(hwnd, parent, width, height):
    """Hides the container, changes its parent, then sizes it, as the app does."""
    user32.ShowWindow(hwnd, SW_HIDE)
    if parent:
        user32.SetWindowLongPtrW(hwnd, GWL_STYLE, WS_CHILD | WS_CLIPCHILDREN)
        assert user32.SetParent(hwnd, parent), c.get_last_error()
    else:
        assert user32.SetParent(hwnd, None), c.get_last_error()
        user32.SetWindowLongPtrW(hwnd, GWL_STYLE, c.c_int32(WS_POPUP | WS_CLIPCHILDREN).value)
    assert user32.SetWindowPos(hwnd, None, 0, 0, width, height,
                               SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)
    if parent:
        user32.ShowWindow(hwnd, SW_SHOWNA)


def create(host, name):
    """The instance and plugin of the first editor of `name`; for 'vst3', the first catalog entry
    that has one."""
    if name in PLUGINS:
        candidates = [PLUGINS[name]]
    else:
        candidates = [('VST3', plugin_id) for plugin_id in host.evaluate(
            'Array.from({length: uapmd.catalog.getCount()}, (_, i) => uapmd.catalog.getPluginAt(i))'
            ".filter(plugin => plugin.format === 'VST3').map(plugin => plugin.pluginId)")]
    for plugin_format, plugin_id in candidates:
        instance = instantiate(host, plugin_format, plugin_id)
        try:
            host.evaluate(f'uapmd.instance({instance}).showUI()')
            return instance, (plugin_format, plugin_id)
        except RuntimeError as error:
            if name in PLUGINS or not any(text in str(error) for text in NO_UI):
                raise
            report(f'SKIP {name}: {plugin_id} has no UI')
            host.evaluate(f'uapmd.instance({instance}).dispose()')
    return None


def instantiate(host, plugin_format, plugin_id):
    instance = host.evaluate(f"uapmd.instancing.create('{plugin_format}', '{plugin_id}', "
                             'uapmd.sequencer.getTrackInfos()[0].trackId)')
    assert instance >= 0, f'Creation failed: {plugin_id}'
    return instance


def end_everywhere(host, instance, plugin, parents):
    """Ends the editor by another project and by `dispose`, in a shown tab, a hidden one and
    before it has a window. Returns the container of one more editor, left open in `parents[0]`."""
    def call_project(api):
        path = json.dumps(str(host.data / 'editor.uapmdz'))
        host.evaluate(f"__replCall('project.{api}', {{filepath: {path}, patches: {{}}}})")

    def open_in(parent, shown):
        host.evaluate(f'uapmd.instance({instance}).showUI()')
        entry, = host.call('poll')['pluginUis']
        container = int(entry['hwnd'])
        if parent:
            move(container, parent, entry['width'], entry['height'])
            if shown:
                # As after a click into the editor.
                user32.SetFocus(user32.FindWindowExW(container, None, None, None))
            else:
                user32.ShowWindow(container, SW_HIDE)
        host.pump(.3)
        return container

    host.evaluate(f'uapmd.instance({instance}).hideUI()')
    call_project('saveArchive')
    for place, parent, shown in [('shown', parents[0], True), ('hidden', parents[1], False), ('unplaced', None, False)]:
        for end in ('project', 'dispose'):
            container = open_in(parent, shown)
            if end == 'project':
                call_project('load')
                instance, = host.evaluate('uapmd.sequencer.getTrackInfos().flatMap(track => track.nodes)'
                                          '.map(node => node.instanceId).filter(id => id >= 0)')
            else:
                host.evaluate(f'uapmd.instance({instance}).dispose()')
            assert host.call('poll')['pluginUis'] == [], f'{place}, {end}: an ended editor is listed'
            host.pump(.3)
            assert not user32.IsWindow(container), f'{place}, {end}: the container is left'
            assert all(map(user32.IsWindow, parents)), f'{place}, {end}: a parent window died'
            assert not shown or user32.GetFocus() == parent, f'{place}, {end}: the keys are lost'
        instance = instantiate(host, *plugin)
    return open_in(parents[0], True)


def main(data, name):
    user32.SetProcessDpiAwarenessContext(w.HANDLE(-4))  # Per monitor v2, as winit sets it.
    parents = []
    host = Host(data)
    shown = None
    try:
        host.open()
        assert host.call('poll')['pluginUis'] == []
        host.call('plugin-ui-dock')
        shown = Shown()
        shown.check(host.pump)
        created = create(host, name)
        if created is None:
            report(f'SKIP {name}: no plugin with a UI in the catalog')
            return
        instance, plugin = created
        editor, = host.call('poll')['pluginUis']
        container = int(editor['hwnd'])
        label = f"{name} = {editor['title']} {editor['width']}x{editor['height']}"
        assert editor['instanceId'] == instance and windows() == [container], editor
        host.pump(.5)
        assert not style(container) & WS_VISIBLE, 'The container became visible'
        assert container not in [hwnd for hwnd, _, _ in shown.events], 'The container was visible for a moment'
        child = user32.FindWindowExW(container, None, None, None)
        assert child, 'No embedded editor'

        def verify(step):
            entry, = host.call('poll')['pluginUis']
            size = entry['width'], entry['height']
            assert int(entry['hwnd']) == container, f'{step}: the container was replaced'
            assert user32.IsWindow(container) and user32.IsWindow(child), f'{step}: a window died'
            assert user32.FindWindowExW(container, None, None, None) == child, f'{step}: the editor was replaced'
            assert client_size(container) == size, (step, client_size(container), size)
            assert window_size(child) == size, (step, window_size(child), size)

        for _ in range(2):
            parents.append(user32.CreateWindowExW(0, 'STATIC', 'hidden parent', WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                                                  0, 0, 1600, 1200, None, None, None, None))
            assert parents[-1]
        for step, parent in [('parent 1', parents[0]), ('parent 2', parents[1]), ('no parent', None)]:
            entry, = host.call('poll')['pluginUis']
            move(container, parent, entry['width'], entry['height'])
            assert bool(style(container) & WS_VISIBLE) == bool(parent), step
            verify(step)
            host.pump(2)
            verify(f'{step}, 2 seconds later')
            host.evaluate(f'uapmd.instance({instance}).hideUI()')
            assert host.call('poll')['pluginUis'] == [], f'{step}: a closed editor is still listed'
            assert not style(container) & WS_VISIBLE, f'{step}: hideUI left the container visible'
            # A wrong size shows whether showUI sizes the container for the style it has now.
            user32.SetWindowPos(container, None, 0, 0, 100, 100, SWP_NOZORDER | SWP_NOACTIVATE)
            host.evaluate(f'uapmd.instance({instance}).showUI()')
            assert not style(container) & WS_VISIBLE, f'{step}: showUI made the container visible'
            verify(f'{step}, reopened')
            reopened, = host.call('poll')['pluginUis']
            host.evaluate(f'uapmd.instance({instance}).showUI()')
            again, = host.call('poll')['pluginUis']
            assert entry['showSerial'] < reopened['showSerial'] < again['showSerial'], f'{step}: showUI left no trace'
        assert container not in [hwnd for hwnd, _, _ in shown.events], 'The container was visible on the desktop'
        container = end_everywhere(host, instance, plugin, parents)
    finally:
        host.call('close')
        if shown:
            user32.UnhookWinEvent(shown.hook)
        for parent in parents:
            user32.DestroyWindow(parent)
    assert not user32.IsWindow(container), 'The container outlived the session'
    report(f'PASS {label}; top-level windows the plugin showed: {", ".join(shown.top_levels()) or "none"}')


if __name__ == '__main__':
    raise SystemExit(run(__file__, main, [(name,) for name in [*PLUGINS, 'vst3']]))
