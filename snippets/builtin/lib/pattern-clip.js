// A phrase on a track of its own for the Step Sequencer. Loading only defines functions.
(() => {
    const rate = () => uapmd.sequencer.getSampleRate();
    // By the clip's name, which its generated file gives it: a clip of a project loaded since
    // may have the same clipId.
    const placed = globalThis.patternClips ??= new Map();

    // Seconds from the timeline's start to the head of `measure` (1 is the first).
    function head(measure) {
        return __replCall('timeline.measureTiming', {measure, beatOffsets:[], snapshot:{
            state:uapmd.timeline.getState(), view:__replCall('timeline.tempoMap', {}), sampleRate:rate()}}).startSeconds;
    }

    // The first measure whose head is at `seconds` or later, give or take a sample or two.
    function measureFrom(seconds) {
        let measure = 1;
        while (head(measure) < seconds - 1e-4) ++measure;
        return measure;
    }

    // Puts `mml` without its tempos, `ticks` long, on the track as its only clip. At 120 all
    // through, the steps are the phrase's: the tempo of an SMF counts from its clip's start
    // on, and the timeline before a clip at another one would move the measures off it. The
    // clip is left out of the song and starts at a measure after seconds(end of the clip in
    // ticks), where a loop of the song from 0 does not play it; a muted track would not sound
    // the notes the Step Sequencer auditions. Returns {clipId, measure, end: the clip's last
    // tick}, the object `on` gives back.
    function place({trackId, mml, ticks, seconds}) {
        const timeline = uapmd.timeline;
        for (const clip of timeline.getClips(trackId)) {
            if (!timeline.removeClip(clip.clipId)) throw new Error('Could not remove clip ' + clip.clipId);
        }
        const song = include('builtin/lib/song.js');
        song.removeOutsideTempos();
        timeline.setTempo(120);
        const end = Math.ceil(ticks / 1920) * 1920;
        const measure = measureFrom(seconds(end));
        const midi = include('builtin/lib/midi.js').writeMml(mml.replace(/(?<!k)t\d+/gi, ''),
            song.outside(getGeneratedMidiPath()));
        const added = timeline.addMidiClip(trackId, Math.round(head(measure) * rate()), midi);
        if (!added.success) throw new Error(added.error);
        const [{name}] = timeline.getClips(trackId);
        // The Step Sequencer edits only measures wholly inside the clip, and the clip ends at
        // its last event: a NOOP keeps the last measure when the notes at its end are removed.
        const {tickResolution} = timeline.getClipUmpEvents(added.clipId);
        if (!timeline.addUmpEvent(added.clipId, end * tickResolution / 480, [0]))
            throw new Error(`Clip ${added.clipId}: the end was rejected`);
        const pattern = {clipId:added.clipId, measure, end};
        placed.set(name, pattern);
        return pattern;
    }

    // What `place` returned for the clip on the track now, or null: also one a run of the
    // snippet before placed, and one that undo brought back.
    function on(trackId) {
        const clip = uapmd.timeline.getClips(trackId).find(c => placed.has(c.name));
        return clip ? placed.get(clip.name) : null;
    }

    // Where the clip's measure nearest to `measure` is on the timeline.
    function range({measure:first, end}, measure) {
        const shown = Math.min(Math.max(measure, first), first + end / 1920 - 1);
        const at = number => Math.round(head(number) * rate());
        return {startSamples:at(shown), endSamples:at(shown + 1)};
    }

    // {mml, empty} of the placed clip's notes in the Step Sequencer's sixteenths, at the
    // tempos of `phrase`. It lasts as long as `phrase`, or the whole clip once a note is put
    // after the phrase's end.
    function mml({clipId, end}, phrase) {
        const lib = include('builtin/lib/notes-mml.js');
        const notes = lib.read(uapmd.timeline.getClipUmpEvents(clipId));
        const last = notes.reduce((tick, note) => Math.max(tick, note.end), 0);
        return {empty:notes.length === 0, mml:lib.write({notes, tempos:phrase.tempos, base:16,
            end:last > phrase.end ? Math.max(last, end) : phrase.end})};
    }

    return {place, on, range, mml};
})();
