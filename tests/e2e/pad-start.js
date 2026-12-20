// How soon the performance pads can be played, and that filling the grid leaves what
// plays alone. The installed plugins and the real catalog; times are ms from Date.now().
// %% initialize the probes
globalThis.padStart = (() => {
    const id = 'Performance pads';
    const format = 'CLAP', plugin = 'Surge XT';
    const heardPeak = 0.001;
    const padCount = 16;
    const blockFrames = 1024;
    const recording = 'debug-buffers/pad-start.wav';
    const pressEvery = 100, pressFor = 30;
    const stopMs = 150;
    const last = ['org.baconpaul.six-sines'];
    // The snippet's shape, with a first patch of a fast attack.
    const options = {
        id, width:960, height:512, xy:{notes:[60], controller:1, color:[45, 56, 76]},
        first:{format, plugin, patch:'patches_factory/Templates/Init Saw.fxp'}, last,
        instrumentNote:60, instrumentChord:'bIIIM7',
        drums:{format, plugin:'sforzando', patch:'Free Sounds/Programs/Analog Industries/CR-909/main.sfz',
            notes:[36, 38, 42], percussion:[37]},
        colors:Array.from({length:padCount}, () => [90, 150, 210])
    };
    const surface = repl.ui.surface;
    const api = {
        addTrack:uapmd.sequencer.addTrack, create:uapmd.instancing.create, instance:uapmd.instance,
        patch:repl.patchState, poll:surface.poll, update:surface.update,
        noteOn:uapmd.sequencer.sendNoteOn
    };
    const pending = [];
    const counts = () => [uapmd.sequencer.getInstanceIds().length, uapmd.sequencer.getTrackInfos().length];
    let start, enabled, pads, pad, instance, presses, polledAt, stops;

    function timed(key, call) {
        const before = Date.now();
        try { return call(); }
        finally {
            if (pad) {
                pad[key + 'At'] ??= before - start;
                pad[key] = (pad[key] || 0) + Date.now() - before;
            }
        }
    }

    // A pad's record runs from its addTrack until its region is enabled.
    function watch() {
        uapmd.sequencer.addTrack = (...args) => {
            pad = {from:Date.now(), at:Date.now() - start, attempts:0};
            return api.addTrack(...args);
        };
        uapmd.instancing.create = (...args) => timed('create', () => api.create(...args));
        repl.patchState = request => {
            if (pad) {
                ++pad.attempts;
                Object.assign(pad, {pluginId:request.pluginId, patch:request.patch});
            }
            return timed('state', () => api.patch(request));
        };
        uapmd.instance = instanceId => {
            const found = api.instance(instanceId);
            const load = found.loadState;
            found.loadState = file => timed('load', () => load.call(found, file));
            return found;
        };
        surface.update = (surfaceId, regions) => {
            const result = api.update(surfaceId, regions);
            for (const [region, look] of Object.entries(regions))
                if (look.enabled) enabled[region] = Date.now() - start;
            if (pad && Object.values(regions).some(look => look.enabled)) {
                const {from, ...times} = pad;
                pads.push({...times, total:Date.now() - from});
                pad = undefined;
            }
            return result;
        };
        surface.poll = surfaceId => {
            const frame = api.poll(surfaceId);
            if (surfaceId === id) {
                const now = Date.now() - start;
                if (now - polledAt > stopMs) stops.push({at:polledAt, ms:now - polledAt});
                polledAt = now;
                pressDue(now);
                frame.events.push(...pending.splice(0));
            }
            return frame;
        };
        uapmd.sequencer.sendNoteOn = (to, note) => {
            instance = to;
            return api.noteOn(to, note);
        };
    }

    function unwatch() {
        uapmd.sequencer.addTrack = api.addTrack;
        uapmd.sequencer.sendNoteOn = api.noteOn;
        uapmd.instancing.create = api.create;
        uapmd.instance = api.instance;
        repl.patchState = api.patch;
        surface.update = api.update;
        surface.poll = api.poll;
    }

    // The peaks of the WAV file at `path` for each `size` frames, its channels together.
    function wavPeaks(path, frames, size) {
        const bytes = Uint8Array.from(repl.file.read(path));
        const header = String.fromCharCode(...bytes.slice(0, 256)).indexOf('data') + 8;
        const data = new DataView(bytes.buffer, header);
        return Array.from({length:Math.floor(frames / size)}, (_, i) => {
            let peak = 0;
            for (let at = i * size * 8; at < (i + 1) * size * 8; at += 4) peak = Math.max(peak, Math.abs(data.getFloat32(at, true)));
            return peak;
        });
    }

    // Whether the master went silent: a long release of the last pad would pass for the next.
    const quiet = () => e2e.waitFor(() => repl.test.observe().peak < heardPeak / 10, 8000);

    function until(probe, ms, what) {
        const end = Date.now() + ms;
        while (!probe()) {
            e2e.assert(Date.now() < end, what);
            repl.processEvents();
        }
    }

    // Queues the presses of the first pad that fell due since the last poll, as a player's
    // clicks wait in the window while this thread is held.
    function pressDue(now) {
        if (!presses) return;
        for (; presses.next <= now; presses.next += presses.down ? pressFor : pressEvery - pressFor) {
            presses.down = !presses.down;
            if (presses.down) presses.made.push({at:presses.next, polled:now});
            send(presses.down ? 'down' : 'up');
        }
    }
    function pressRepeatedly() { presses = {next:Date.now() - start, down:false, made:[]}; }
    function endPresses() {
        const {made, down} = presses;
        presses = undefined;
        if (down) send('up');
        return made;
    }

    const send = kind => pending.push({kind, region:1, x:0.5, y:0.5});
    const enabledCount = () => Object.keys(enabled).length;
    const fill = count => until(() => enabledCount() >= count, 60000, `${count} pads were not enabled`);

    // Runs `run` and holds the first pad from when it is enabled. {open, enabled, sound} are
    // the ms since the start.
    function begin(run = () => include('builtin/lib/performance-pads.js').open(options)) {
        uapmd.audio.setEngineEnabled(true);
        e2e.assert(quiet(), 'The master does not go quiet');
        const scope = repl.scope.target();
        const path = repl.test.recordWav(recording);
        enabled = {};
        pads = [];
        pad = undefined;
        stops = [];
        polledAt = 0;
        start = Date.now();
        run();
        const open = Date.now() - start;
        // A press before its pad can play is lost, and leaves no note behind.
        e2e.assert(!enabledCount(), 'A pad was enabled before an audio block passed');
        until(() => enabled[1] !== undefined, 5000, 'The first pad was not enabled');
        send('down');
        until(() => repl.test.observe().peak > heardPeak, 5000, 'The first pad is silent');
        const {frames} = repl.test.stopWav();
        repl.scope.setTarget(scope);
        // From the recording, because making the next pad holds this thread while the note
        // starts. Its first frame is at most one block after the start.
        const size = 48;
        const heard = wavPeaks(path, frames, size).findIndex(peak => peak > heardPeak) * size + blockFrames;
        return {open, enabled:enabled[1], sound:Math.round(heard * 1000 / uapmd.sequencer.getSampleRate())};
    }

    function release() {
        send('up');
        until(() => !pending.length, 5000, 'The pads did not poll');
    }

    // ms from the start until pad i + 1 can play.
    const ready = () => Array.from({length:padCount}, (_, i) => enabled[i + 1]);

    return {id, limit:200, last, pressRepeatedly, endPresses, padCount, counts, watch, unwatch, quiet, until, begin, release, fill, ready, wavPeaks, recording,
        pads:() => pads, stops:() => stops, since:() => Date.now() - start, instance:() => instance};
})();

// %% wait for the catalog
{
    const start = Date.now();
    e2e.assert(e2e.waitFor(() => repl.catalogsReady(), 60000), 'The catalog was not read');
    ({catalogReady:Date.now() - start});
}

// %% play the first pad within 200 ms, then again while the last pads are open or being made
{
    const {counts, begin, release, fill, limit} = padStart;
    padStart.before = counts();
    padStart.watch();
    const runs = [];
    // The first run is cold; the second replaces two pads, the third the second's, and the
    // last a whole grid.
    for (const next of [2, 5, padStart.padCount, 3]) {
        const run = begin();
        // Windows sometimes holds the opening of the state file just written for about a
        // second, whatever loads it. That wait is reported, not judged.
        const {load} = padStart.pads()[0];
        const held = load > 500 ? load : 0;
        e2e.assert(run.sound - held <= limit, `The first pad sounded after ${JSON.stringify({...run, load})}`);
        release();
        fill(next);
        runs.push({...run, held, ready:padStart.ready()});
    }
    ({runs});
}

// %% close the pads in the middle of making them, by each way to close
{
    const {counts, begin, release, fill, until, before} = padStart;
    const gone = how => {
        until(() => e2e.same(counts(), before), 5000, `${how} left ${counts()} instances and tracks, not ${before}`);
        e2e.wait(200);
        e2e.assert(e2e.same(counts(), before) && !globalThis.performancePadSession, `${how}: a pad was made after the end`);
    };
    release();
    repl.ui.close(padStart.id);
    gone('Closing the window');
    for (const pads of [1, 4]) {
        begin();
        release();
        fill(pads);
        globalThis.performancePadSession();
        gone('Ending the session');
    }
    // A run replaced before it is done, then closed before the replaced tracks are gone.
    begin();
    release();
    fill(3);
    begin();
    release();
    globalThis.performancePadSession();
    gone('Closing a replacing run');
}

// %% hold the first pad while the others are made
{
    const {begin, release, fill, until} = padStart;
    begin();
    const madeBefore = padStart.ready().filter(Boolean).length;
    // Quiet enough for the auto gain to raise it: at unity the note peaks at about 0.05.
    const synth = uapmd.instance(padStart.instance());
    synth.setParameterValue(synth.getParameters().find(p => p.name === 'Global Volume').id, 0.70);
    release();
    e2e.wait(300);
    const misses = () => __remidy_audio_worker_diagnostics().timingCounters.deadlineMisses;
    const missed = misses();
    const scope = repl.scope.target();
    const path = repl.test.recordWav(padStart.recording);
    const recordedAt = padStart.since();
    uapmd.sequencer.sendNoteOn(padStart.instance(), 60);
    fill(padStart.padCount);
    e2e.wait(200);
    const {frames} = repl.test.stopWav();
    repl.scope.setTarget(scope);
    uapmd.sequencer.sendNoteOff(padStart.instance(), 60);
    // 10 ms each, from where the gain has settled.
    const skipped = 60;
    const peaks = padStart.wavPeaks(path, frames, uapmd.sequencer.getSampleRate() / 100).slice(skipped);
    const sorted = [...peaks].sort((a, b) => a - b);
    const median = sorted[sorted.length >> 1], highest = sorted[sorted.length - 1];
    // UAPMD drops the audio block that meets a change of its tracks. Anything longer is a
    // dropout of its own, or the gain back at unity.
    const gaps = [];
    peaks.forEach((peak, i) => {
        if (peak > median * 0.8) return;
        const last = gaps[gaps.length - 1];
        // `at` is on the clock of the pads' times.
        const at = recordedAt + (i + skipped) * 10;
        if (last && last.at + last.windows * 10 === at) ++last.windows;
        else gaps.push({at, windows:1});
    });
    const result = {seconds:peaks.length / 100, madeBefore, gaps, median, highest,
        deadlineMisses:misses() - missed, lateBatch:repl.test.observe().lateBatch, pads:padStart.pads()};
    e2e.assert(madeBefore < 4, `${madeBefore} pads were made before the note`);
    e2e.assert(median > 0.08 && highest < median * 1.25 && gaps.length <= padStart.padCount
        && gaps.every(gap => gap.windows <= 3), `The held pad changed: ${JSON.stringify(result)}`);
    globalThis.performancePadSession();
    result;
}

// %% press the first pad every 100 ms while the others are made
{
    const {begin, release, quiet, last, padCount} = padStart;
    const limit = 900;
    begin();
    release();
    e2e.assert(quiet(), 'The first pad does not go quiet');
    const scope = repl.scope.target();
    const path = repl.test.recordWav(padStart.recording);
    const recordedAt = padStart.since();
    padStart.pressRepeatedly();
    e2e.assert(e2e.waitFor(() => padStart.ready().every(Boolean), 60000), `Only these pads were enabled: ${padStart.ready()}`);
    e2e.wait(300);
    const presses = padStart.endPresses();
    e2e.wait(300);
    const {frames} = repl.test.stopWav();
    repl.scope.setTarget(scope);
    const pads = padStart.pads();
    const late = pads.filter(pad => last.includes(pad.pluginId));
    // A press is delayed until the pads take it, then until it sounds. Only a note after a
    // silence shows its start, and the note held when a pad is made has none before the next:
    // every press is given the slowest start seen. The recording starts up to a block after
    // `recordedAt`: `blockMs` makes the times an upper bound.
    const blockMs = 1024 * 1000 / uapmd.sequencer.getSampleRate(), quietMs = 8;
    const quietPeak = 0.02, loudPeak = 0.04;
    const onsets = [], loud = [];
    let silent = quietMs;
    padStart.wavPeaks(path, frames, uapmd.sequencer.getSampleRate() / 1000).forEach((peak, ms) => {
        if (peak <= quietPeak) ++silent;
        if (peak < loudPeak) return;
        const at = recordedAt + ms + blockMs;
        loud.push(at);
        if (silent >= quietMs) onsets.push(at);
        silent = 0;
    });
    const taken = [...new Set(presses.map(press => press.polled))];
    const mute = taken.filter(at => !loud.some(time => time >= at && time < at + 100));
    e2e.assert(!mute.length, `The presses taken at ${mute} ms are silent`);
    const starts = taken.flatMap((at, i) => onsets.filter(time => time >= at && time < (taken[i + 1] ?? Infinity)).slice(0, 1)
        .map(time => time - at));
    e2e.assert(starts.length * 2 > taken.length, `Only ${starts.length} of ${taken.length} notes show their start`);
    const toSound = Math.max(...starts);
    const delays = [];
    for (const {at, polled} of presses) {
        const met = pads.filter(pad => pad.at < polled && pad.at + pad.total > at);
        if (met.some(pad => late.includes(pad))) continue;
        // Opening a state file and reading samples hold this thread within these two calls, for
        // as long as they take. A wait beyond what the kit's samples take (about 150 ms) is
        // reported, not judged.
        const held = met.flatMap(({state = 0, load = 0}) => [state, load]).filter(ms => ms > 200).reduce((a, b) => a + b, 0);
        delays.push({at, ms:Math.round(polled - at + toSound), held, pads:met.map(pad => pad.pluginId)});
    }
    delays.sort((a, b) => b.ms - a.ms);
    const ready = padStart.ready().sort((a, b) => a - b);
    const result = {startedAt:Date.now() - padStart.since(), presses:presses.length, judged:delays.length, toSound:Math.round(toSound), worst:delays.slice(0, 3),
        eleventh:ready[10], others:ready[padCount - 1 - late.length], all:ready[padCount - 1], stops:padStart.stops(), pads};
    e2e.assert(delays.length > 10, `Too few presses: ${JSON.stringify(result)}`);
    e2e.assert(delays.every(({ms, held}) => ms - held <= limit), `A press was answered late: ${JSON.stringify(result)}`);
    // The plugin that is slow to make stops the pads once, when all others can play.
    e2e.assert(late.length <= 1 && late.every(pad => pad === pads[pads.length - 1]
        && padStart.stops().filter(stop => stop.at + stop.ms > pad.at && stop.ms > limit).length <= 1),
        `The late pad came early or stopped the pads again: ${JSON.stringify(result)}`);
    globalThis.performancePadSession();
    result;
}

// %% run the snippet itself
{
    const run = padStart.begin(() => include('builtin/try-performance-pads.js'));
    padStart.release();
    padStart.fill(padStart.padCount);
    padStart.unwatch();
    globalThis.performancePadSession();
    e2e.assert(e2e.same(padStart.counts(), padStart.before), 'The closed pads left a track or an instance');
    ({...run, ready:padStart.ready(), pads:padStart.pads()});
}
