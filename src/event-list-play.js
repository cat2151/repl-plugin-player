({action, seconds, start, end}) => {
    const sequencer = uapmd.sequencer;
    const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;
    // A stop or seek takes effect in the next audio block; the following step waits for it.
    const nextBlock = () => {
        const before = blocks();
        const deadline = Date.now() + 1000;
        while (blocks() === before) {
            if (Date.now() >= deadline) throw new Error('Event List: no audio block in 1 s');
            repl.processEvents();
        }
    };
    switch (action) {
    case 'play':
        uapmd.audio.setEngineEnabled(true);
        // `startPlayback` plays from 0; a stopped transport resumes at the jumped position.
        if (uapmd.timeline.getState().isPlaying) {
            sequencer.stopPlayback();
            nextBlock();
        }
        sequencer.jumpPlayback(seconds);
        nextBlock();
        sequencer.resumePlayback();
        break;
    case 'stop':
        // Stopping a stopped transport leaves a flush pending that drops the next NoteOn.
        if (uapmd.timeline.getState().isPlaying) sequencer.stopPlayback();
        break;
    case 'stopAt': {
        // Only playback that got near `end`, not one started elsewhere since.
        const state = uapmd.timeline.getState();
        const at = state.playheadSamples / sequencer.getSampleRate();
        if (state.isPlaying && at >= end - 0.25 && at <= end + 1) sequencer.stopPlayback();
        break;
    }
    case 'repeat': {
        const rate = sequencer.getSampleRate();
        repl.timeline.setLoop(Math.round(start * rate), Math.round(end * rate));
        break;
    }
    case 'clearRepeat':
        repl.timeline.clearLoop();
        break;
    }
    return action;
}
