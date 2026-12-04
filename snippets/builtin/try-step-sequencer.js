// %% @text name_try_step_sequencer
// @search step sequencer grid midi clip track loop ステップ シーケンサー 打ち込み トラック ループ
{
    const view = 'builtin/step-sequencer';
    if (repl.ui.enableExtension(view, {
        title:repl.text('step_sequencer_restart_title'),
        text:repl.text('step_sequencer_restart_text')
    })) {
        const stepTrack = 0;
        const measures = 4;
        const demo = include('builtin/lib/tutorial.js');
        demo.reset();
        demo.prepareInstrument({track:stepTrack, format:'CLAP', plugin:'Surge XT',
            patch:'patches_factory/Templates/Init Saw.fxp'});
        const trackId = include('builtin/lib/tracks.js').idOf(stepTrack);
        for (const clip of uapmd.timeline.getClips(trackId)) {
            if (!uapmd.timeline.removeClip(clip.clipId))
                throw new Error(repl.text('snippet_14', {clipId:clip.clipId}));
        }
        uapmd.timeline.setTempo(120);
        const clipId = uapmd.timeline.createEmptyMidiClip(trackId, 0, 480, 120);
        // A NOOP at the end keeps the empty clip four measures long.
        const tpqn = uapmd.timeline.getClipUmpEvents(clipId).tickResolution;
        if (!uapmd.timeline.addUmpEvent(clipId, tpqn * 4 * measures, [0]))
            throw new Error(`Clip ${clipId}: the end was rejected`);
        const clip = uapmd.timeline.getClips(trackId).find(c => c.clipId === clipId);
        repl.ui.openExtension(view, 'steps', {trackId, measure:1});
        repl.timeline.setLoop(0, clip.durationSamples);
        uapmd.audio.setEngineEnabled(true);
        uapmd.sequencer.startPlayback();
    }
}
