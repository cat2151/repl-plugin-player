"""Check the performance pads in the windows of the real app with the real mouse and keyboard.

playing: the snippet chosen in the Snippets window, the first pad clicked as soon as its window is
    there, all pads made, the plug-in's UI opened by the button, JC-303's note changed by y of the
    XY pad, and a phrase that repeats, goes on with another pad's sound and stops at Space.
typing: right after the window opened, the keys play without a click, also with the Japanese input
    method on.
docking: the pads docked into the main window are there again after the app was closed.

Takes the mouse, the keyboard and the foreground for about two minutes, only from 23:00 to 07:15.
Nothing is heard. Times are in ms; the app sees its input and output once a frame.

Usage: python scripts/check-performance-pads.py [playing | typing | docking] [--shots DIRECTORY]
"""
import itertools
import sys

from plugin_ui_app import *
from real_input import *

PADS, SNIPPETS, SNIPPET = 'Performance pads', 'Snippets', 'try-performance-pads'
XY, FIRST_PAD, PAD_COUNT = 0, 1, 16
JC303, CUTOFF = 'JC303', 'Cutoff'
# In the pads' window, in points: what is above the canvas, the margin around it, the place of
# the button from the right, and the size of the canvas with the middle of the first pad in it.
HEADER, MARGIN, SHOW_UI = 80, 8, (184, 66)
CANVAS, FIRST_MIDDLE = (960, 512), (543, 79)
# In the main window with LAYOUT, as parts of its size: a point in the first pad docked there.
DOCKED = .71, .326
LAYOUT = "repl.ui.replaceLayout({row:[{view:'editor', width:1}, {view:'console', width:2}]});"
# In the main window: the text of the JavaScript pane, where the pads' window does not reach.
TEXT = 1400, 850
VK_SPACE, VK_ESCAPE = 0x20, 0x1B
SIXTEENTH = 60000 / 128 / 4
# The keys of a phrase and the 16ths they are pressed on.
PHRASE = list(zip('ADGSF', (0, 3, 6, 8, 12)))
WM_IME_CONTROL, IMC_GETOPENSTATUS, IMC_SETOPENSTATUS = 0x0283, 5, 6
PROBE = """// %% probe
globalThis.padProbe = (() => {
    const {surface} = repl.ui, {show, poll, update, setTitle} = surface;
    const enabled = {}, labels = {}, shown = [], events = [], pulses = [], titles = [], levels = [];
    let sampled;
    surface.show = definition => {
        shown.push({at:Date.now(), rects:definition.regions.map(region => region.rect)});
        for (const region of Object.keys(enabled)) delete enabled[region];
        return show(definition);
    };
    surface.update = (id, regions) => {
        for (const [region, look] of Object.entries(regions)) {
            if (look.enabled) enabled[region] = Date.now();
            if (look.label) labels[region] = look.label;
            if (look.pulse) pulses.push([Date.now(), Number(region)]);
        }
        return update(id, regions);
    };
    surface.poll = id => {
        const frame = poll(id);
        for (const event of frame.events) events.push({at:Date.now(), ...event});
        return frame;
    };
    surface.setTitle = (id, title, instance) => {
        titles.push({at:Date.now(), title, instance});
        return setTitle(id, title, instance);
    };
    repl.tasks.every('pad probe', 10, () => {
        const {peak, rms} = repl.test.observe();
        levels.push([Date.now(), peak, rms, sampled?.()]);
    });
    return {
        dump:() => JSON.stringify({enabled, labels, shown, events, pulses, titles, levels,
            now:Date.now(), rate:uapmd.sequencer.getSampleRate(), trace:repl.test.loopTrace()}),
        sample(instance, name) {
            const plugin = uapmd.instance(instance), {id} = plugin.getParameters().find(p => p.name === name);
            sampled = () => plugin.getParameterValue(id);
        }
    };
})();
// The trace needs a stopped engine, as it is before the pads open.
uapmd.audio.setEngineEnabled(false);
for (const end = Date.now() + 5000; repl.test.observe().dispatcherPlaying && Date.now() < end;) repl.processEvents();
repl.test.loopTrace(true);
"""

imm32 = c.WinDLL('imm32')
imm32.ImmGetDefaultIMEWnd.argtypes, imm32.ImmGetDefaultIMEWnd.restype = [w.HWND], w.HWND
user32.SendMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user32.SendMessageW.restype = c.c_ssize_t
numbers = itertools.count()
shots = None


def now():
    return time.time() * 1000


def client(hwnd):
    """Left, top, width and height of the client area on the screen."""
    rect = w.RECT()
    user32.GetClientRect(w.HWND(hwnd), c.byref(rect))
    return *on_screen(hwnd, (0, 0)), rect.right, rect.bottom


def shot(hwnd, name):
    if shots:
        from PIL import ImageGrab
        left, top, width, height = client(hwnd)
        ImageGrab.grab((left, top, left + width, top + height), all_screens=True).save(shots / f'{name}.png')


def evaluate(app, code):
    """The text that `code` ends with, run as the document of the JavaScript pane."""
    title = f'// %% check {next(numbers)}\n'
    app.run(app.window(MAIN), title + code)

    def result():
        found = [event['details'] for event in app.events()
                 if event['event'] == 'evaluation' and title.strip() in event['details']['code']]
        return found and found[0]
    value = app.wait(lambda: f'the result of {code}', result)['result']
    assert value['ok'], value
    return json.loads(value['value']['result'])


def look(app):
    """What the probe saw so far."""
    return json.loads(evaluate(app, 'padProbe.dump();'))


def begin(app):
    main = app.window(MAIN)
    raise_(main, 60, 40, 1500, 950)
    app.run(main, PROBE)
    app.wait('the probe', lambda: any(event['event'] == 'evaluation' and 'pad probe' in event['details']['code']
                                      for event in app.events()))
    return main


def choose(app, main):
    """Chooses the snippet with the mouse; the time of the click on it."""
    left, top, width, height = app.where(main, SNIPPETS)
    press_at(app, round(left + width / 2), round(top + height / 2))
    release()
    lower(main)
    for letter in 'PERFORMANCE':
        key(app, ord(letter), after=.02)
    time.sleep(.3)
    left, top, width, height = app.where(main, SNIPPET)
    press_at(app, round(left + width / 2), round(top + height / 2))
    at = now()
    user32.mouse_event(MOUSE_UP, 0, 0, 0, 0)
    return at


class Canvas:
    """Where the regions are in `hwnd`, measured by two clicks on one pad."""

    def __init__(self, app, hwnd, start):
        self.app, self.hwnd = app, hwnd
        points = [start, (start[0] + 30, start[1] + 30)]
        before = len(look(app)['events'])
        for point in points:
            click(app, hwnd, point)
        seen = look(app)
        downs = [event for event in seen['events'][before:] if event['kind'] == 'down']
        assert len(downs) == 2 and downs[0]['region'] == downs[1]['region'] != XY, downs
        self.rects = seen['shown'][-1]['rects']
        left, top, width, height = self.rects[downs[0]['region']]
        a, b = [(left + down['x'] * width, top + down['y'] * height) for down in downs]
        self.scale = 30 / (b[0] - a[0])
        self.left, self.top = start[0] - a[0] * self.scale, start[1] - a[1] * self.scale

    def point(self, region, x=.5, y=.5):
        left, top, width, height = self.rects[region]
        return (round(self.left + (left + x * width) * self.scale), round(self.top + (top + y * height) * self.scale))

    def click(self, region):
        click(self.app, self.hwnd, self.point(region))

    def press(self, region, x=.5, y=.5):
        press_at(self.app, *on_screen(self.hwnd, self.point(region, x, y)))


def filled(app, seconds=60):
    end = time.monotonic() + seconds
    while True:
        seen = look(app)
        if len(seen['enabled']) == PAD_COUNT:
            return seen
        assert time.monotonic() < end, f'only the pads {list(seen["enabled"])} were made'
        time.sleep(1)


def own_window(app):
    """The window of the pads, once it has its size."""
    pads = app.wait('the window of the pads', lambda: app.window(PADS))
    app.wait('its size', lambda: client(pads)[2:] == CANVAS)
    return pads


def first_pad(hwnd):
    """The middle of the first pad in the pads' own window."""
    _, _, width, height = client(hwnd)
    size = width - 2 * MARGIN, height - HEADER - MARGIN
    scale = min(size[0] / CANVAS[0], size[1] / CANVAS[1])
    return (round(width / 2 + (FIRST_MIDDLE[0] - CANVAS[0] / 2) * scale),
            round(HEADER + size[1] / 2 + (FIRST_MIDDLE[1] - CANVAS[1] / 2) * scale))


def click_first(app, at):
    """Clicks at the screen's `at` again and again from when the window of the pads is there."""
    user32.SetCursorPos(*at)
    pads = None
    end = time.monotonic() + 5
    while not pads or root_at(*at) != pads:
        assert time.monotonic() < end, 'the window of the pads did not come'
        pads = app.window(PADS)
        time.sleep(.002)
    there = now()
    for i in range(12):
        user32.SetCursorPos(at[0] + i % 2, at[1])
        time.sleep(.01)
        assert owned(app, user32.WindowFromPoint(w.POINT(*at))), 'another program covers the app'
        user32.mouse_event(MOUSE_DOWN, 0, 0, 0, 0)
        time.sleep(.02)
        user32.mouse_event(MOUSE_UP, 0, 0, 0, 0)
        time.sleep(.01)
    return there


def soonest(app, chosen, there):
    """The steps from the click on the snippet at `chosen` to the sound of the first pad."""
    seen = look(app)
    shown = next(show['at'] for show in seen['shown'] if show['at'] >= chosen - 20)
    down = next(event['at'] for event in seen['events']
                if event['at'] >= shown and event['kind'] == 'down' and event['region'] == FIRST_PAD)
    heard = next(at for at, peak, *_ in seen['levels'] if at >= down and peak > .001)
    return {'script shown': shown - chosen, 'window on the screen': there - chosen,
            'first pad enabled': seen['enabled'][str(FIRST_PAD)] - chosen, 'first click taken': down - chosen,
            'heard': heard - chosen, 'heard after the start of the app': heard - app.started * 1000}


def rounded(times):
    return {name: round(ms) for name, ms in times.items()}


def ons(seen, instance, since=0):
    """[ms, pitch] of the notes that began at the plug-in `instance`, from the event `since` on."""
    return [[event['frame'] * 1000 / seen['rate'], event['note']] for event in seen['trace']['events'][since:]
            if event['on'] and event['instance'] == instance]


def hanging(seen):
    held = {}
    for event in seen['trace']['events']:
        at = event['instance'], event['note']
        held[at] = held.get(at, 0) + (1 if event['on'] else -1)
    return [at for at, count in held.items() if count]


def bands(path, rate, start, end):
    """The level in dB of each half octave from 50 Hz, from `start` to `end` as parts of the WAV file."""
    import numpy
    data = path.read_bytes()[path.read_bytes().index(b'data') + 8:]
    samples = numpy.frombuffer(data[:len(data) // 8 * 8], '<f4')[::2]
    samples = samples[int(start * len(samples)):int(end * len(samples))]
    power = numpy.abs(numpy.fft.rfft(samples * numpy.hanning(len(samples)))) ** 2
    pitch = numpy.fft.rfftfreq(len(samples), 1 / rate)
    edges = 50 * 2 ** (numpy.arange(17) / 2)
    return [10 * numpy.log10(power[(pitch >= low) & (pitch < high)].sum() + 1e-9)
            for low, high in zip(edges, edges[1:])]


def apart(one, other):
    """The mean difference in dB, without the bands that are hardly heard."""
    heard = [abs(a - b) for a, b in zip(one, other) if a > max(one) - 50]
    return sum(heard) / len(heard)


def open_soon(app, main):
    """Opens the pads from the Snippets window and plays the first one as soon as it can be."""
    chosen = choose(app, main)
    pads = own_window(app)
    return pads, soonest(app, chosen, click_first(app, on_screen(pads, first_pad(pads))))


def playing(app):
    main = begin(app)
    pads, times = open_soon(app, main)
    print('opened', rounded(times), flush=True)
    seen = filled(app)
    print(f'all pads after {max(seen["enabled"].values()) - seen["shown"][-1]["at"]}', flush=True)
    shot(pads, 'pads')
    canvas = Canvas(app, pads, first_pad(pads))

    canvas.press(FIRST_PAD)
    shot(pads, 'lit')
    release()
    title = look(app)['titles'][-1]
    before = set(app.windows())
    _, _, width, _ = client(pads)
    click(app, pads, (width - SHOW_UI[0], SHOW_UI[1]))
    ui, = app.wait('the UI of the plug-in', lambda: set(app.windows()) - before)
    container, = app.wait('the editor in it', lambda: windows(ui, CONTAINER_CLASS))
    app.wait('the editor to be shown', lambda: visible(container))
    time.sleep(1)
    name = text(ui, user32.GetWindowTextW)
    assert name.startswith(title['title'].split(' / ')[0]), (name, title)
    shot(ui, 'ui')
    print(f'show UI opened {name}', flush=True)
    user32.PostMessageW(w.HWND(ui), WM_CLOSE, 0, 0)
    app.wait('the end of the UI', lambda: not user32.IsWindowVisible(w.HWND(ui)))

    cutoff(app, pads, canvas, seen)
    phrase(app, canvas)


def cutoff(app, pads, canvas, seen):
    region = next((int(region) for region, label in seen['labels'].items() if label[0] == JC303), None)
    if region is None:
        print(f'SKIP {JC303} is not installed')
        return
    canvas.click(region)
    instance = look(app)['titles'][-1]['instance']
    evaluate(app, f"padProbe.sample({instance}, '{CUTOFF}'); repl.test.recordWav('debug-buffers/cutoff.wav'); 'recording';")
    began = now()
    low, high = .9, .1
    canvas.press(XY, .3, low)
    time.sleep(2.5)
    user32.SetCursorPos(*on_screen(pads, canvas.point(XY, .3, high)))
    moved = now()
    time.sleep(.1)
    shot(pads, 'xy')
    time.sleep(2.4)
    ended = now()
    release()
    recorded = json.loads(evaluate(app, 'JSON.stringify(repl.test.stopWav());'))
    stopped = now()
    seen = look(app)
    values = [value for at, _, _, value in seen['levels'] if began < at < ended and value is not None]
    assert max(values) - min(values) > .7, f'{CUTOFF} went from {min(values)} to {max(values)}'
    notes = [pitch for _, pitch in ons(seen, instance)][-10:]
    assert len(set(notes)) == 1, notes
    # The clocks and the recording are some ms apart, so some time beside each change is left out.
    total = recorded['frames'] * 1000 / seen['rate']
    offset = stopped - total

    def part(start, end):
        return bands(app.data / 'debug-buffers/cutoff.wav', seen['rate'], (start - offset) / total, (end - offset) / total)
    began, moved, ended = began + 500, moved + 500, ended - 300
    middle = (began + moved - 800) / 2
    dark = part(middle, moved - 800)
    steady, changed = apart(dark, part(began, middle)), apart(dark, part(moved, ended))
    print(f'{JC303}: {CUTOFF} {min(values):.2f} to {max(values):.2f} changes the sound by {changed:.1f} dB; '
          f'before, it changed by {steady:.1f} dB', flush=True)
    assert changed > max(1, 1.5 * steady), 'y does not change the sound'


def phrase(app, canvas):
    canvas.click(FIRST_PAD)
    seen = look(app)
    first, since = seen['titles'][-1]['instance'], len(seen['trace']['events']) + 2
    # A look gives the keys to the main window; the click takes them back, with a note of its own.
    canvas.click(FIRST_PAD)
    assert user32.GetForegroundWindow() == canvas.hwnd, 'the pads are not in front'
    start = time.perf_counter()
    for letter, sixteenth in PHRASE:
        time.sleep(max(0, start + sixteenth * SIXTEENTH / 1000 - time.perf_counter()))
        key(app, ord(letter), held=.08, after=0)
    bar = 16 * SIXTEENTH
    time.sleep(4.2 * bar / 1000)
    seen = look(app)
    heard = ons(seen, first, since)
    by_hand, repeated = heard[:len(PHRASE)], heard[len(PHRASE):]
    assert len(repeated) >= 3 * len(PHRASE), heard
    for i, (at, pitch) in enumerate(repeated):
        bars, step = divmod(i, len(PHRASE))
        due = repeated[0][0] + bars * bar + PHRASE[step][1] * SIXTEENTH
        assert abs(at - due) <= 2 and pitch == by_hand[step][1], (i, at - due, pitch, by_hand)
    print(f'the phrase {[pitch for _, pitch in by_hand]} repeated {len(repeated) / len(PHRASE):.1f} times', flush=True)

    second = FIRST_PAD + 1
    since = len(look(app)['trace']['events'])
    canvas.click(second)
    time.sleep(2 * bar / 1000)
    seen = look(app)
    other = seen['titles'][-1]['instance']
    assert other != first and len(ons(seen, other, since)) >= len(PHRASE), ons(seen, other, since)
    last = seen['trace']['events'][-1]['instance']
    assert last == other, f'the notes go to {last} after pad {second}, of {other}, was clicked'
    canvas.click(second)
    key(app, VK_SPACE)
    count = len(look(app)['trace']['events'])
    time.sleep(1.5 * bar / 1000)
    seen = look(app)
    assert len(seen['trace']['events']) == count, 'the phrase goes on after Space'
    assert not hanging(seen), hanging(seen)
    assert not seen['trace']['overflow'], 'the trace is full'
    print('it went on with the sound of another pad, and stopped at Space', flush=True)


def typing(app):
    main = begin(app)

    def play(letters):
        """Types `letters` into the pads' window, which nothing clicks, as soon as it is in front."""
        pads = own_window(app)
        app.wait('the pads in front', lambda: user32.GetForegroundWindow() == pads)
        for letter in letters:
            key(app, ord(letter), held=.05, after=.05)
        return [event['key'] for event in look(app)['events'] if event['kind'] == 'keydown'], pads

    choose(app, main)
    letters = 'ASDFG' * 2
    typed, pads = play(letters)
    assert ''.join(typed) == letters, typed
    filled(app)
    assert ons(look(app), look(app)['titles'][-1]['instance']), 'the keys are silent'
    print('the keys play without a click', flush=True)

    code = (ROOT / f'snippets/builtin/{SNIPPET}.js').read_text(encoding='utf-8')
    user32.PostMessageW(w.HWND(pads), WM_CLOSE, 0, 0)
    app.wait('the end of the window', lambda: not app.window(PADS))
    click(app, main, TEXT)
    ime = imm32.ImmGetDefaultIMEWnd(main)
    opened = user32.SendMessageW(ime, WM_IME_CONTROL, IMC_GETOPENSTATUS, 0)

    def turned_on():
        # A window takes it only once its text field has the focus.
        user32.SendMessageW(ime, WM_IME_CONTROL, IMC_SETOPENSTATUS, 1)
        time.sleep(.2)
        return user32.SendMessageW(ime, WM_IME_CONTROL, IMC_GETOPENSTATUS, 0) == 1
    try:
        app.wait('the input method to be on', turned_on)
        key(app, ord('A'))
        shot(main, 'ime-editor')
        key(app, VK_ESCAPE)
        key(app, VK_ESCAPE)
        before = len(typed)
        app.run(main, code)
        typed, pads = play('SDF')
        shot(pads, 'ime-pads')
        assert ''.join(typed[before:]) == 'SDF', typed
        # While a plug-in is made, the window takes neither the click nor the keys.
        filled(app)
        click(app, main, TEXT)
        click(app, pads, first_pad(pads))
        before = len(look(app)['events'])
        click(app, pads, first_pad(pads))
        key(app, ord('A'))
        after = [event['key'] for event in look(app)['events'][before:] if event['kind'] == 'keydown']
        assert after == ['A'], after
    finally:
        click(app, main, TEXT)
        user32.SendMessageW(ime, WM_IME_CONTROL, IMC_SETOPENSTATUS, opened)
    print('also with the input method on', flush=True)


def docking(app):
    main = begin(app)
    evaluate(app, LAYOUT + " 'done';")
    time.sleep(.5)
    choose(app, main)
    pads = own_window(app)
    # The button docks into the row of tabs clicked last.
    app.press(main, 'Console')
    click(app, pads, DOCK)
    app.wait('docked', lambda: not app.window(PADS))
    filled(app)
    _, _, width, height = client(main)
    start = round(width * DOCKED[0]), round(height * DOCKED[1])
    before = Canvas(app, main, start)
    shot(main, 'docked')
    end(app)
    app.kill()

    app.start()
    ready(app)
    main = begin(app)
    choose(app, main)
    filled(app)
    assert not app.window(PADS), 'the pads are in a window of their own'
    after = Canvas(app, main, start)
    shot(main, 'docked-again')
    far = max(abs(a - b) for a, b in zip(before.point(PAD_COUNT) + before.point(XY), after.point(PAD_COUNT) + after.point(XY)))
    assert far <= 2, f'{far} pixels from where they were docked'
    print(f'docked again {far} pixels from there after a restart', flush=True)


if __name__ == '__main__':
    if '--shots' in sys.argv:
        at = sys.argv.index('--shots')
        shots = Path(sys.argv[at + 1])
        shots.mkdir(parents=True, exist_ok=True)
        del sys.argv[at:at + 2]
    main(playing, typing, docking, limit=120, layout_auto=True)
