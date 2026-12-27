// How long the master output falls silent when a setting of builtin/lib/arpeggiator.js changes
// while it plays, measured with `e2e.gaps`. The default patch of the instrument the E2E init
// creates holds its level while a note is held. This script owns its settings; it reads no snippet.

// %% fixture
globalThis.arpGap = (() => {
    const lib = include('builtin/lib/arpeggiator.js');
    const sr = uapmd.sequencer.getSampleRate();
    const settings = {key:0, base:'majorPentatonic', type:'up', octaves:1, offset:1,
        noteValue:240, velocity:100, bpm:120, progression:'I', loop:'arpeggio'};
    const step = settings.noteValue / 480 * 60 / settings.bpm * sr;
    const listen = ms => {
        for (const end = Date.now() + ms; Date.now() < end;) e2e.wait(20);
    };
    // Waits for the part `from`..`from + 0.1` of a step.
    const reach = from => {
        const part = () => uapmd.timeline.getState().playheadSamples % step / step;
        for (const end = Date.now() + 3000; !(part() >= from && part() < from + 0.1);) {
            e2e.assert(Date.now() < end, `The playhead never was at ${from} of a step`);
            repl.processEvents();
        }
    };
    return {lib, settings, stepMs:step / sr * 1000, listen, reach, player:undefined};
})();

// %% play without a change has no gap
{
    const t = arpGap;
    t.player = t.lib.play(0, t.settings);
    t.listen(1000);
    const result = e2e.gaps('arpeggiator-gap-steady', () => t.listen(5000));
    e2e.assert(result.ms > 4500, `The recording is short: ${JSON.stringify(result)}`);
    e2e.assert(result.gaps.length === 0, `Gaps without a change: ${JSON.stringify(result)}`);
    result;
}

// %% ten key changes of the timeline version each make a gap up to the next step
{
    const t = arpGap;
    const parts = [];
    const result = e2e.gaps('arpeggiator-gap-timeline', () => {
        for (let i = 1; i <= 10; i++) {
            const from = 0.1 * (1 + i % 6);
            t.listen(2 * t.stepMs);
            t.reach(from);
            t.player.update({...t.settings, key:i});
            parts.push(from);
        }
        t.listen(2 * t.stepMs);
    });
    const summary = {...result, parts};
    e2e.assert(result.gaps.length === 10, `Not one gap per change: ${JSON.stringify(summary)}`);
    result.gaps.forEach(({ms}, i) => e2e.assert(ms <= (1 - parts[i]) * t.stepMs + 10,
        `Gap ${i} outlasts the step: ${JSON.stringify(summary)}`));
    summary;
}

// %% remove the player
arpGap.player.stop();

// %% notes that end 8 ms before the next are counted one by one
{
    const t = arpGap;
    const ms = 8;
    repl.sequence.set({track:0, steps:[[72], [76]], bpm:t.settings.bpm, beats:0.5,
        gate:1 - ms / t.stepMs, velocity:30000});
    uapmd.sequencer.startPlayback();
    t.listen(1000);
    const result = e2e.gaps('arpeggiator-gap-short', () => t.listen(2000));
    repl.sequence.clear();
    uapmd.sequencer.stopPlayback();
    const steps = result.ms / t.stepMs;
    e2e.assert(Math.abs(result.gaps.length - steps) <= 1 && result.gaps.every(gap => gap.ms <= ms),
        `Short gaps were missed: ${JSON.stringify(result)}`);
    result;
}
