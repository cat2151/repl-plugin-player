// Carries out what a Pattern Sequencer action asks of the engine, in this order: the edit of
// the clip `clipId` as one undo step (ADR 0051; `events` is how many events the edit was made
// against), Note Offs for the notes it cut, an undo, the note sounded for listening ended
// (`silence`) and a new one started (`listen`), playing from `play` seconds, and a stop.
// Returns the note `listen` started, which `silence` takes later, or null.
({trackId, clipId, events, write, noteOffs = [], undo = false, silence, listen, play, stop = false}) => {
    const {sequencer, timeline, mutations} = uapmd;
    const task = 'patternSequencer.listen';
    const note = (target, on) => repl.midi.note({...target, velocity: on ? 100 : 0, on});
    const finished = jobId => {
        const deadline = Date.now() + 1000;
        let job = mutations.getJob(jobId);
        while (job.state === 'pending' || job.state === 'running') {
            if (Date.now() >= deadline) throw new Error('Pattern Sequencer: the edit took over 1 s');
            // Without the tasks: one of them may open a history step, as a render does.
            __replCall('control.processEvents', {});
            job = mutations.getJob(jobId);
        }
        if (job.state !== 'completed') throw new Error(`Pattern Sequencer: ${JSON.stringify(job)}`);
    };
    // A stop or seek takes effect in the next audio block.
    const nextBlock = () => {
        const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;
        const before = blocks();
        const deadline = Date.now() + 1000;
        while (blocks() === before) {
            if (Date.now() >= deadline) throw new Error('Pattern Sequencer: no audio block in 1 s');
            repl.processEvents();
        }
    };
    const trackIndex = sequencer.getTrackInfos().findIndex(track => track.trackId === trackId);
    const instanceId = trackIndex < 0 ? -1 : include('builtin/lib/plugins.js').instrumentOn(trackIndex);
    if (write) {
        const read = timeline.getClipUmpEvents(clipId).events.length;
        // An edit made against other events would remove the wrong ones.
        if (read !== events) throw new Error(`Pattern Sequencer: ${clipId} has ${read} events, not ${events}`);
        const begun = sequencer.beginCompound('pattern-sequencer');
        if (!begun.success) throw new Error(`Pattern Sequencer: ${begun.error}`);
        let failed = null;
        // `remove` runs from the highest index, so the indices still to remove stay put.
        for (const index of write.remove)
            if (!failed && !timeline.removeUmpEvent(clipId, index)) failed = `event ${index} was not removed`;
        for (const {tick, words} of write.add)
            if (!failed && !timeline.addUmpEvent(clipId, tick, words)) failed = `${words} at ${tick} was not added`;
        finished((failed ? sequencer.cancelCompound() : sequencer.endCompound()).jobId);
        if (failed) throw new Error(`Pattern Sequencer: ${failed} to ${clipId}`);
    }
    if (instanceId >= 0)
        for (const {pitch, channel, group} of noteOffs) note({instanceId, note: pitch, channel, group}, false);
    if (undo && sequencer.getHistoryState().canUndo) finished(sequencer.undo().jobId);
    if (silence || listen) {
        repl.tasks.cancel(task);
        if (silence) note(silence, false);
    }
    let sounding = null;
    if (listen && instanceId >= 0) {
        sounding = {instanceId, note: listen.pitch, channel: listen.channel, group: listen.group};
        note(sounding, true);
        const held = sounding;
        repl.tasks.every(task, 350, () => {
            repl.tasks.cancel(task);
            note(held, false);
        });
    }
    if (play !== undefined && play !== null) {
        uapmd.audio.setEngineEnabled(true);
        if (timeline.getState().isPlaying) {
            sequencer.stopPlayback();
            nextBlock();
        }
        sequencer.jumpPlayback(play);
        nextBlock();
        sequencer.resumePlayback();
    }
    if (stop && timeline.getState().isPlaying) sequencer.stopPlayback();
    return sounding;
}
