// Use a test-owned quiet synth and measure the actual UAPMD master output.
// %% quiet instrument
globalThis.padGainFixture = (() => {
    const track = 0;
    const {instanceId} = include('builtin/lib/patch.js').use({
        format:'CLAP', plugin:'Surge XT', patch:'patches_factory/Templates/Init Saw.fxp', track
    });
    const synth = uapmd.instance(instanceId);
    const volume = synth.getParameters().find(p => p.name === 'Global Volume');
    e2e.assert(volume, 'Missing Surge XT Global Volume');
    uapmd.audio.setEngineEnabled(true);
    e2e.wait(250);
    const patchVolume = synth.getParameterValue(volume.id);
    synth.setParameterValue(volume.id, 0.70);
    e2e.wait(250);
    return {instanceId, patchVolume};
})();

// %% boost the first held chord and the next held single note
{
    const {instanceId} = padGainFixture;
    const single = [60];
    const chord = [60, 64, 67];
    function heldPeak(notes) {
        e2e.assert(e2e.waitFor(() => repl.test.observe().peak < 0.0001, 5000), 'Release never went quiet');
        for (const note of notes) uapmd.sequencer.sendNoteOn(instanceId, note);
        const {peak} = e2e.observe(350);
        for (const note of notes) uapmd.sequencer.sendNoteOff(instanceId, note);
        return peak;
    }
    const singleBaseline = heldPeak(single);
    const chordBaseline = heldPeak(chord);
    for (const peak of [singleBaseline, chordBaseline])
        e2e.assert(peak > 0.001 && peak < 0.15, `Unexpected baseline ${peak}`);
    repl.audio.setPadAutoGain([instanceId]);
    const firstChord = heldPeak(chord);
    const nextSingle = heldPeak(single);
    // Start a single note while the chord is still releasing.
    for (const note of chord) uapmd.sequencer.sendNoteOn(instanceId, note);
    e2e.wait(350);
    for (const note of chord) uapmd.sequencer.sendNoteOff(instanceId, note);
    for (const note of single) uapmd.sequencer.sendNoteOn(instanceId, note);
    e2e.wait(1200);
    const {peak:overTail} = e2e.observe(350);
    for (const note of single) uapmd.sequencer.sendNoteOff(instanceId, note);
    repl.audio.setPadAutoGain([]);
    const bypass = heldPeak(single);
    e2e.assert(firstChord > chordBaseline * 1.5, `First chord: ${chordBaseline} -> ${firstChord}`);
    const chordGain = firstChord / chordBaseline;
    const singleGain = nextSingle / singleBaseline;
    e2e.assert(singleGain > chordGain * 1.25, `Boost did not recover: ${chordGain} -> ${singleGain}`);
    e2e.assert(overTail > nextSingle * 0.9, `Stuck under the chord tail: ${overTail} < ${nextSingle}`);
    e2e.assert(bypass > singleBaseline * 0.8 && bypass < singleBaseline * 1.2,
        `Bypass: ${singleBaseline} -> ${bypass}`);
    ({singleBaseline, chordBaseline, firstChord, nextSingle, overTail, bypass});
}

// %% follow the gain through four slow attacks
{
    const {instanceId} = padGainFixture;
    const synth = uapmd.instance(instanceId);
    const parameter = name => {
        const found = synth.getParameters().find(p => p.name === name);
        e2e.assert(found, `Missing Surge XT ${name}`);
        return found.id;
    };
    const volume = parameter('Global Volume');
    const attack = parameter('A Amp EG Attack');
    const note = 72;
    const oneSecond = 8 / 13; // Surge XT's envelope times run from 2^-8 s at 0 to 2^5 s at 1.
    synth.setParameterValue(attack, oneSecond);

    // The master peak at the end of each audio block, from the first block that sounds.
    // Counting blocks, not time, lines up two runs whose Note Ons fall differently in a block.
    function envelope(ms) {
        const peaks = [];
        const end = Date.now() + ms;
        let first;
        while (Date.now() < end) {
            const {peak, blocks} = repl.test.observe();
            if (first === undefined && peak > 0.00001) first = blocks;
            if (first !== undefined) peaks[blocks - first] = peak;
            e2e.wait(4);
        }
        return Array.from(peaks, peak => peak || null);
    }
    const play = () => Array.from({length:4}, () => {
        uapmd.sequencer.sendNoteOn(instanceId, note);
        const peaks = envelope(1600);
        uapmd.sequencer.sendNoteOff(instanceId, note);
        e2e.wait(300);
        return peaks;
    });

    const db = ratio => Math.round(200 * Math.log10(ratio)) / 10;
    // dB between two envelopes at every block both runs observed.
    const compare = (peaks, reference) => peaks.map((peak, i) =>
        peak && reference[i] ? db(peak / reference[i]) : null);
    // The lowest and highest gain of a note, as medians of 5 blocks (0.1 s): the peak of one
    // block can be 1 dB off with the oscillator's phase, while a gain that moves stays off.
    // The first blocks are left out, where one sample of delay is a large ratio.
    function range(gains) {
        const known = gains.slice(5).filter(gain => gain !== null);
        const settled = known.slice(4).map((_, i) =>
            known.slice(i, i + 5).sort((a, b) => a - b)[2]);
        const lowest = Math.min(...settled), highest = Math.max(...settled);
        return {lowest, highest, spread:Number((highest - lowest).toFixed(1))};
    }
    const round = peaks => peaks.map(peak => peak && Number(peak.toFixed(4)));

    function measure(level) {
        synth.setParameterValue(volume, level);
        e2e.wait(250);
        const bypass = play();
        repl.audio.setPadAutoGain([instanceId]);
        const gained = play();
        repl.audio.setPadAutoGain([]);
        // The mean, because the peak of one block moves with the oscillator's phase.
        const reference = bypass[0].map((_, i) => {
            const peaks = bypass.map(peaks => peaks[i]).filter(Boolean);
            return peaks.length ? peaks.reduce((sum, peak) => sum + peak, 0) / peaks.length : null;
        });
        e2e.assert(reference[5] < reference[60] * 0.5, `Not a slow attack: ${reference}`);
        const gains = gained.map(peaks => compare(peaks, reference));
        // How far one note without auto gain is from their mean: the error of this method.
        const error = Math.max(...bypass
            .flatMap(peaks => compare(peaks, reference).slice(5)).map(Math.abs));
        const ranges = gains.map(range);
        const result = {level, error, ranges, gains,
            bypassPeaks:round(reference), gainedPeaks:round(gained[1])};
        // The first note is raised only once it has grown; the later ones keep that gain.
        for (const {lowest, spread} of ranges.slice(1))
            e2e.assert(lowest > 1 && spread <= 1, `The gain moved: ${JSON.stringify(result)}`);
        return result;
    }
    [0.70, padGainFixture.patchVolume].map(measure);
}
