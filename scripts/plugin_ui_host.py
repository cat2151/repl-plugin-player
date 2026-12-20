"""uapmd_host.dll without the exe, for the tests of native plugin editors.

`run` starts the test again as a child process with a temporary data directory: the DLL
keeps its diagnostic streams open until the process exits, so only a parent can delete them,
and a crash inside a plugin shows up as the child's exit code.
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
import traceback

import native_text

ROOT = Path(__file__).resolve().parents[1]
user32 = c.WinDLL('user32', use_last_error=True)
user32.FindWindowExW.argtypes = [w.HWND, w.HWND, w.LPCWSTR, w.LPCWSTR]
user32.FindWindowExW.restype = w.HWND
user32.GetWindowThreadProcessId.argtypes = [w.HWND, c.POINTER(w.DWORD)]
user32.IsWindowVisible.argtypes = [w.HWND]
user32.IsWindow.argtypes = [w.HWND]
user32.GetClientRect.argtypes = [w.HWND, c.POINTER(w.RECT)]
user32.GetWindowRect.argtypes = [w.HWND, c.POINTER(w.RECT)]
user32.PeekMessageW.argtypes = [c.POINTER(w.MSG), w.HWND, w.UINT, w.UINT, w.UINT]
user32.TranslateMessage.argtypes = [c.POINTER(w.MSG)]
user32.DispatchMessageW.argtypes = [c.POINTER(w.MSG)]
user32.DispatchMessageW.restype = c.c_ssize_t
user32.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]

# The DLL redirects the CRT's stdout and stderr, so a child reports through copies.
_streams = {}


def report(text, stream=1):
    os.write(_streams[stream], (text + '\n').encode('utf-8'))


def windows():
    """This process's top-level editor containers."""
    result, previous = [], None
    while True:
        hwnd = user32.FindWindowExW(None, previous, 'RemidyContainerWindow', None)
        if not hwnd:
            return result
        owner = w.DWORD()
        user32.GetWindowThreadProcessId(hwnd, c.byref(owner))
        if owner.value == os.getpid():
            result.append(hwnd)
        previous = hwnd


class Host:
    def __init__(self, data):
        self.data = data
        cache = Path(os.environ['LOCALAPPDATA']) / 'repl-plugin-player/uapmd/plugin-list-cache.json'
        if cache.is_file():
            shutil.copy2(cache, data / cache.name)
        self.dll = c.CDLL(str(ROOT / 'build/out/uapmd_host.dll'))
        self.text_callback = native_text.register(self.dll)
        self.dll.repl_request.argtypes = [c.c_char_p]
        self.dll.repl_request.restype = c.c_char_p

    def call(self, command, **arguments):
        reply = json.loads(self.dll.repl_request(json.dumps(dict(command=command, **arguments)).encode()))
        if not reply['ok']:
            raise RuntimeError(reply.get('error'))
        return reply

    def evaluate(self, code):
        result = self.call('eval', code=code)['result']
        return None if result == 'undefined' else json.loads(result)

    def pump(self, seconds=.2):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self.call('poll')
            # No winit in this harness: supply its normal message loop here.
            message = w.MSG()
            for _ in range(64):
                if not user32.PeekMessageW(c.byref(message), None, 0, 0, 1):
                    break
                user32.TranslateMessage(c.byref(message))
                user32.DispatchMessageW(c.byref(message))
            time.sleep(.01)

    def open(self):
        """Opens the session and returns once scripts can read the plugin catalog."""
        self.call('open', data=str(self.data), diagnostics=str(self.data / 'native'))
        self.evaluate((ROOT / 'src/script-api.js').read_text(encoding='utf-8'))
        deadline = time.monotonic() + 120
        while not self.call('poll')['scanned']:
            assert time.monotonic() < deadline, 'Scan timed out'
            self.pump()


def run(script, main, cases=((),), timeout=180):
    """The exit code of `script`: one child per case, each calling `main(data, *case)`."""
    if len(sys.argv) > 1:
        _streams.update({1: os.dup(1), 2: os.dup(2)})
        try:
            main(Path(sys.argv[1]), *sys.argv[2:])
            return 0
        except Exception:
            report(traceback.format_exc(), 2)
            return 1
    failed = 0
    for case in cases:
        with tempfile.TemporaryDirectory(prefix='repl-plugin-ui-') as temporary:
            code = subprocess.run([sys.executable, script, temporary, *case], timeout=timeout).returncode
        if code:
            print(f'FAIL {" ".join(case)} exit code {code:#x}'.replace('  ', ' '), file=sys.stderr, flush=True)
            failed = 1
    return failed
