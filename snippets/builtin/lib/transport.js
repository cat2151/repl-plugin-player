// Transport operations that wait for the audio. Loading only defines functions.
(() => {
    // How many blocks the audio has processed; it stands while the engine is off.
    const blocks = () => __remidy_audio_worker_diagnostics().timingCounters.realtimeBlocks;

    // A stop or a jump takes effect in the next audio block, and a note right after the stop's
    // flush is silenced (ADR 0033): what follows either waits for the block.
    function nextBlock() {
        const before = blocks();
        const deadline = Date.now() + 1000;
        while (blocks() === before) {
            if (Date.now() >= deadline) throw new Error('transport: no audio block in 1 s');
            repl.processEvents();
        }
    }

    // Loops from the timeline's start to endSamples, from the start at each call.
    function loop(endSamples) {
        repl.timeline.setLoop(0, endSamples);
        uapmd.audio.setEngineEnabled(true);
        if (uapmd.timeline.getState().isPlaying) {
            uapmd.sequencer.stopPlayback();
            nextBlock();
        }
        repl.buffers.stopPreview();
        uapmd.sequencer.startPlayback();
    }

    // Plays from startSamples to endSamples once, from the start at each call, and runs
    // ended() from the task `task` when the end is reached or the transport was stopped or
    // moved elsewhere. Cancelling the task leaves the transport playing.
    function playOnce(task, {startSamples, endSamples}, ended) {
        const {sequencer, timeline} = uapmd;
        const rate = sequencer.getSampleRate();
        // The transport has no end to stop at, and the task sees it pass only afterwards: a
        // loop of the last 1/32 s keeps it off the notes past the end meanwhile.
        const tail = Math.max(startSamples, endSamples - Math.round(rate / 32));
        repl.tasks.cancel(task);
        uapmd.audio.setEngineEnabled(true);
        repl.buffers.stopPreview();
        if (timeline.getState().isPlaying) {
            sequencer.stopPlayback();
            nextBlock();
        }
        repl.timeline.setLoop(tail, endSamples);
        sequencer.jumpPlayback(startSamples / rate);
        nextBlock();
        sequencer.resumePlayback();
        // The state says that it plays from the next block on.
        nextBlock();
        let last = null;
        repl.tasks.every(task, 10, () => {
            const {isPlaying, playheadSamples} = timeline.getState();
            if (isPlaying && playheadSamples >= startSamples && playheadSamples < endSamples) {
                if (playheadSamples >= tail) last ??= Date.now() + (endSamples - playheadSamples) / rate * 1000;
                if (last === null || Date.now() < last) return;
            }
            repl.tasks.cancel(task);
            ended();
        });
    }

    return {blocks, nextBlock, loop, playOnce};
})();
