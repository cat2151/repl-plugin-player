"""The release app with a plug-in editor, for the checks that show its windows.

It runs with LOCALAPPDATA pointing at a temporary directory, so the user's settings and a
running app are left alone. Its playback is muted. Text is set and buttons are pressed through UI Automation.
"""
import ctypes as c
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / 'target/release/repl-plugin-player.exe'
MAIN, WINIT_CLASS, CONTAINER_CLASS = 'REPL Plugin Player', 'Window Class', 'RemidyContainerWindow'
EDITOR, EFFECT = 'Surge XT (CLAP)', 'Surge XT Effects (CLAP)'
RUN, NEIGHBOUR = 'Run all', 'JavaScript'
# On the button of a pane's window, in points from its client area's top left.
DOCK = 30, 18
WM_CLOSE, WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP = 0x0010, 0x0200, 0x0201, 0x0202
MK_LBUTTON, GA_PARENT = 1, 1
SW_SHOWNOACTIVATE, SW_MINIMIZE = 4, 6
SWP_NOSIZE, SWP_NOZORDER, SWP_NOACTIVATE = 0x1, 0x4, 0x10
# Seconds of one run of the app.
LIMIT = 70
SHOW = """// %% show
{
    const track = 0;
    const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
    const id = include('builtin/lib/plugins.js').ensureInstrument(track, {format:'CLAP', plugin:'Surge XT'});
    repl.track.setVolume(track, 0);
    playLoopParts({main:prepareLoopPart(track, '>cg<cg')}, 120);
    uapmd.instance(id).showUI();
}
"""
# The standard library has no UI Automation client. One request and one reply per line.
AUTOMATION = """
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
[Console]::InputEncoding = [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$element = [Windows.Automation.AutomationElement]
while ($null -ne ($line = [Console]::In.ReadLine())) {
    try {
        $request = $line | ConvertFrom-Json
        if ($request.name) { $wanted = $element::NameProperty, $request.name }
        else { $wanted = $element::ControlTypeProperty, [Windows.Automation.ControlType]::Edit }
        $wanted = New-Object Windows.Automation.PropertyCondition $wanted
        $found = $element::FromHandle([IntPtr][long]$request.hwnd).FindFirst('Descendants', $wanted)
        if (!$found) { throw 'not there' }
        if ($request.read) {
            $value = $found.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
            ConvertTo-Json -Compress @{ done = $true; text = $value }
            continue
        }
        if ($request.where) {
            $at = $found.Current.BoundingRectangle
            if ($at.IsEmpty) { throw 'not shown' }
            ConvertTo-Json -Compress @{ done = $true; at = @($at.X, $at.Y, $at.Width, $at.Height) }
            continue
        }
        $press = $null
        if ($found.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$press)) { $press.Invoke() }
        elseif ($request.name) { $found.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle() }
        else { $found.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($request.value) }
        '{"done": true}'
    } catch { ConvertTo-Json -Compress @{ error = "$_" } }
}
"""

user32 = c.WinDLL('user32')
user32.SetProcessDpiAwarenessContext.argtypes = [w.HANDLE]
user32.GetAncestor.argtypes = [w.HWND, w.UINT]
user32.GetAncestor.restype = w.HWND
user32.FindWindowExW.restype = w.HWND
MonitorVisitor = c.WINFUNCTYPE(w.BOOL, w.HANDLE, w.HDC, c.POINTER(w.RECT), w.LPARAM)
WindowVisitor = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def text(hwnd, read):
    buffer = c.create_unicode_buffer(256)
    read(w.HWND(hwnd), buffer, 256)
    return buffer.value


def windows(parent, window_class):
    """Windows of `window_class` below `parent`, visible or not."""
    found = []

    @WindowVisitor
    def visit(hwnd, _):
        if text(hwnd, user32.GetClassNameW) == window_class:
            found.append(hwnd)
        return True

    user32.EnumChildWindows(w.HWND(parent), visit, 0)
    return found


def visible(hwnd):
    return bool(user32.IsWindowVisible(w.HWND(hwnd)))


class ThreadInput(c.Structure):
    _fields_ = [('size', w.DWORD), ('flags', w.DWORD), ('active', w.HWND), ('focus', w.HWND), ('capture', w.HWND),
                ('menu', w.HWND), ('moved', w.HWND), ('caret', w.HWND), ('caret_rect', w.RECT)]


def keys(hwnd):
    """The window that the keys typed into the app of `hwnd` go to."""
    state = ThreadInput(c.sizeof(ThreadInput))
    user32.GetGUIThreadInfo(user32.GetWindowThreadProcessId(w.HWND(hwnd), None), c.byref(state))
    return state.focus


def give_keys(hwnd):
    """As a click into `hwnd` does, also while another app is in front."""
    here, there = c.windll.kernel32.GetCurrentThreadId(), user32.GetWindowThreadProcessId(w.HWND(hwnd), None)
    assert user32.AttachThreadInput(here, there, True)
    user32.SetFocus(w.HWND(hwnd))
    user32.AttachThreadInput(here, there, False)
    assert keys(hwnd) == hwnd, 'the editor does not take the keys'


def place(parent, hwnd):
    """Left, top, width and height of `hwnd` in the client area of `parent`, in pixels."""
    rect, origin = w.RECT(), w.POINT()
    user32.GetWindowRect(w.HWND(hwnd), c.byref(rect))
    user32.ClientToScreen(w.HWND(parent), c.byref(origin))
    return rect.left - origin.x, rect.top - origin.y, rect.right - rect.left, rect.bottom - rect.top


class App:
    def __init__(self, directory, limit=LIMIT, **status):
        self.directory, self.limit = directory, limit
        self.data = directory / 'repl-plugin-player'
        (self.data / 'uapmd').mkdir(parents=True)
        cache = Path(os.environ['LOCALAPPDATA']) / 'repl-plugin-player/uapmd/plugin-list-cache.json'
        if cache.is_file():
            shutil.copy2(cache, self.data / 'uapmd' / cache.name)
        player = Path(os.environ['LOCALAPPDATA']) / 'cat-plugin-player'
        if (player / 'plugin-icons').is_dir():
            shutil.copytree(player / 'plugin-icons', directory / player.name / 'plugin-icons')
            shutil.copy2(player / 'plugin-list-cache.json', directory / player.name)
        (self.data / 'status.json').write_text(json.dumps({'easy': False, **status}), encoding='utf-8')
        self.start()

    def start(self):
        """Also again after `kill`, with the files of the run before."""
        self.earlier_logs = set(self.logs())
        self.deadline = time.monotonic() + self.limit
        self.started = time.time()
        self.process = subprocess.Popen([str(EXE), '--lang', 'en', '--silent'],
                                        env=dict(os.environ, LOCALAPPDATA=str(self.directory)))
        self.automation = subprocess.Popen(['powershell', '-NoProfile', '-Command', AUTOMATION],
                                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding='utf-8')

    def wait(self, what, condition, seconds=15):
        end = min(self.deadline, time.monotonic() + seconds)
        while True:
            assert self.process.poll() is None, f'the app ended with {self.process.returncode:#x} before {what}'
            result = condition()
            if result:
                return result
            assert time.monotonic() < end, f'timeout: {what() if callable(what) else what}'
            time.sleep(.05)

    def ask(self, **request):
        """The reply to one request, with `done` or `error` in it."""
        self.automation.stdin.write(json.dumps(request) + '\n')
        self.automation.stdin.flush()
        return json.loads(self.automation.stdout.readline())

    def automate(self, **request):
        """Retries until the element is there and takes the request."""
        reply = {}

        def done():
            reply.clear()
            reply.update(self.ask(**request))
            return 'done' in reply
        self.wait(lambda: f'{request}: {reply}', done, 30)
        return reply

    def press(self, hwnd, name):
        self.automate(hwnd=hwnd, name=name)

    def text(self, hwnd):
        """The document of the JavaScript pane."""
        return self.automate(hwnd=hwnd, read=True).get('text')

    def where(self, hwnd, name):
        """Left, top, width and height of the element on the screen, in pixels."""
        return self.automate(hwnd=hwnd, name=name, where=True)['at']

    def click(self, hwnd, point):
        """Queues a click to the window; eframe gives no pane window to UI Automation.

        All messages at once: with the real pointer elsewhere, Windows soon reports that the
        pointer left the window.
        """
        scale = user32.GetDpiForWindow(w.HWND(hwnd)) / 96
        x, y = (round(value * scale) for value in point)
        for message, held, dx in [(WM_MOUSEMOVE, 0, 2), (WM_MOUSEMOVE, 0, 0),
                                  (WM_LBUTTONDOWN, MK_LBUTTON, 0), (WM_LBUTTONUP, 0, 0)]:
            user32.PostMessageW(w.HWND(hwnd), message, w.WPARAM(held), w.LPARAM(y << 16 | x + dx))

    def run(self, hwnd, code):
        """Replaces the document of the JavaScript pane, the only text field, and runs it."""
        self.automate(hwnd=hwnd, value=code)
        time.sleep(.3)
        self.press(hwnd, RUN)

    def run_later(self, hwnd, code):
        """Runs it once the tab with the code has had the time to go behind another."""
        self.run(hwnd, f"""// %% later
repl.tasks.every('later', 2500, () => {{
    repl.tasks.cancel('later');
    {code}
}});
""")

    def windows(self):
        """Its visible top-level windows."""
        found = []

        @WindowVisitor
        def visit(hwnd, _):
            owner = w.DWORD()
            user32.GetWindowThreadProcessId(w.HWND(hwnd), c.byref(owner))
            if owner.value == self.process.pid and visible(hwnd):
                found.append(hwnd)
            return True

        user32.EnumWindows(visit, 0)
        return found

    def window(self, title):
        def titled(hwnd):
            return text(hwnd, user32.GetClassNameW) == WINIT_CLASS and text(hwnd, user32.GetWindowTextW) == title
        return next(filter(titled, self.windows()), None)

    def logs(self):
        return [path for path in (self.data / 'logs').glob('*.jsonl') if '.frames.' not in path.name]

    def events(self):
        logs = [path for path in self.logs() if path not in self.earlier_logs]
        if not logs:
            return []
        lines = logs[0].read_text(encoding='utf-8', errors='replace').split('\n')[:-1]
        return [json.loads(line) for line in lines]

    def playback(self):
        """The latest periodic observation of the engine."""
        found = [event['details']['values'] for event in self.events()
                 if event['event'] == 'observation' and 'values' in event['details']]
        return found[-1] if found else None

    def close(self):
        """The exit code after the main window is asked to close."""
        user32.PostMessageW(w.HWND(self.window(MAIN)), WM_CLOSE, 0, 0)
        return self.process.wait(20)

    def kill(self):
        self.automation.kill()
        subprocess.run(['taskkill', '/T', '/F', '/PID', str(self.process.pid)], capture_output=True)
        self.process.wait()
        self.automation.wait()
        time.sleep(.5)  # Let the temporary directory's files be released.


def open_editor(app):
    """The main window, the editor's own and its container."""
    main = app.window(MAIN)
    app.run(main, SHOW)
    own = app.wait('the window of the editor', lambda: app.window(EDITOR), 60)
    container, = app.wait('the editor in its window', lambda: windows(own, CONTAINER_CLASS))
    app.wait('the editor to be shown', lambda: visible(container))
    return main, own, container


def dock(app, main, own, container, title=EDITOR):
    app.click(own, DOCK)
    app.wait('docked', lambda: user32.GetAncestor(container, GA_PARENT) == main and visible(container))
    app.wait('the end of its window', lambda: not app.window(title))


def editor_in(container):
    return user32.FindWindowExW(w.HWND(container), None, None, None)


def ready(app):
    app.wait('the main window', lambda: app.window(MAIN), 40)
    app.wait('the engine', lambda: any(event['event'] == 'ready' for event in app.events()), 60)


def end(app):
    """Closes the app, which had no errors."""
    errors = [event for event in app.events() if event['event'] == 'error']
    assert not errors, errors
    code = app.close()
    assert code == 0, f'exit code {code:#x}'


def main(*checks, **options):
    """Runs the checks named on the command line, or all, each with an App(**options) of its own."""
    user32.SetProcessDpiAwarenessContext(w.HANDLE(-4))  # Per monitor v2, as winit sets it.
    checks = {check.__name__: check for check in checks}
    for name in sys.argv[1:] or checks:
        hour = int(time.strftime('%H%M'))
        assert hour >= 2300 or hour < 715, 'Windows may appear only from 23:00 to 07:15'
        with tempfile.TemporaryDirectory(prefix='plugin-ui-pane-', ignore_cleanup_errors=True) as directory:
            app = App(Path(directory), **options)
            try:
                ready(app)
                checks[name](app)
                end(app)
            finally:
                app.kill()
        print(f'PASS {name}', flush=True)
