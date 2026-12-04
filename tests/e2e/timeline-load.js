// `timeline-load`: a project with many MIDI events, imported from an SMF the way a user
// imports one, for `src/gui/dock/timeline_load_probe.rs` to measure the UI stalls of the
// timeline reads while it is stopped, looping and edited from panes.

// %% import tracks
// `tracks` SMF tracks of `notes` sixteenths each (480 ticks per quarter), one clip each.
// A cell that waits for the import job gives `undefined`, so `imported` gives the result.
({tracks, notes}) => {
    const vlq = value => {
        const bytes = [value & 0x7f];
        while ((value >>= 7) > 0) bytes.unshift((value & 0x7f) | 0x80);
        return bytes;
    };
    const chunk = (name, body) => [...name].map(c => c.charCodeAt(0)).concat(
        [24, 16, 8, 0].map(shift => (body.length >> shift) & 0xff), body);
    const track = events => {
        let last = 0;
        const body = [];
        for (const [tick, bytes] of events.sort((a, b) => a[0] - b[0])) {
            body.push(...vlq(tick - last), ...bytes);
            last = tick;
        }
        return chunk('MTrk', body.concat([0, 0xff, 0x2f, 0]));
    };
    const conductor = track([[0, [0xff, 0x51, 3, 0x07, 0xa1, 0x20]], [0, [0xff, 0x58, 4, 4, 2, 24, 8]]]);
    const music = [];
    for (let t = 0; t < tracks; t++) {
        const events = [];
        for (let n = 0; n < notes; n++) {
            const key = 48 + (n * 7 + t * 3) % 36;
            events.push([n * 120, [0x90 | (t % 16), key, 100]], [n * 120 + 110, [0x80 | (t % 16), key, 0]]);
        }
        music.push(...track(events));
    }
    const header = chunk('MThd', [0, 1, 0, tracks + 1, 0x01, 0xe0]);
    const path = getGeneratedMidiPath();
    mmlabc_to_smf.pass4_midi.save_midi_file(header.concat(conductor, music), path);
    const {jobId} = uapmd.timeline.importMidiTracks(path);
    const job = e2e.waitFor(() => {
        const job = uapmd.mutations.getJob(jobId);
        return job.state !== 'pending' && job;
    }, 120000);
    if (job?.state !== 'completed') throw new Error(`Import failed: ${JSON.stringify(job)}`);
    const ids = job.result.importedTracks.map(({trackId}) => trackId);
    const events = ids.flatMap(trackId => uapmd.timeline.getClips(trackId))
        .filter(clip => clip.clipType === 'midi')
        .reduce((sum, clip) => sum + uapmd.timeline.getClipUmpEvents(clip.clipId).events.length, 0);
    globalThis.timelineLoad = {ids, events};
}

// %% imported
globalThis.timelineLoad

// %% play loop
({seconds}) => {
    repl.timeline.setLoop(0, uapmd.sequencer.getSampleRate() * seconds);
    uapmd.sequencer.jumpPlayback(0);
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
}

// %% stop transport
() => {
    if (uapmd.timeline.getState().isPlaying) uapmd.sequencer.stopPlayback();
    repl.timeline.clearLoop();
}

// %% open panes
({trackId}) => {
    repl.ui.openExtension('builtin/event-list', 'events', {trackId});
    repl.ui.openExtension('builtin/step-sequencer', 'steps', {trackId, measure:1});
}


// %% event count
({trackId}) => uapmd.timeline.getClips(trackId)
    .filter(clip => clip.clipType === 'midi')
    .reduce((sum, clip) => sum + uapmd.timeline.getClipUmpEvents(clip.clipId).events.length, 0)

// %% save project
// The imported project as the user saves one, for the user to open with `repl.project.load`.
({name}) => repl.project.saveArchive(repl.project.directory() + '/' + name)

// %% reload project
// Opens the saved project again and counts the MIDI events of all its tracks.
({path}) => {
    repl.project.load(path);
    return uapmd.sequencer.getTrackInfos()
        .flatMap(track => uapmd.timeline.getClips(track.trackId))
        .filter(clip => clip.clipType === 'midi')
        .reduce((sum, clip) => sum + uapmd.timeline.getClipUmpEvents(clip.clipId).events.length, 0);
}
