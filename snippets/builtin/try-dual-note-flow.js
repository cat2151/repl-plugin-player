// %% @text name_try_dual_note_flow
// @search note flow midi clip track 0 1 loop ノート フロー トラック ループ
{
    const noteFlow = 'builtin/note-flow';
    if (repl.ui.enableExtension(noteFlow, {
        title:repl.text('dual_note_flow_restart_title'),
        text:repl.text('dual_note_flow_restart_text')
    })) {
        const melodyTrack = 0;
        const bassTrack = 1;
        const demo = include('builtin/lib/tutorial.js');
        const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
        demo.reset();
        if (uapmd.sequencer.getTrackInfos().length <= bassTrack) {
            const job = uapmd.sequencer.addTrack();
            if (job.state !== 'completed') throw new Error(repl.text('dual_note_flow_track'));
        }
        for (const track of [melodyTrack, bassTrack]) {
            demo.prepareInstrument({track, format:'CLAP', plugin:'Surge XT',
                patch:'patches_factory/Templates/Init Saw.fxp'});
        }
        const tracks = uapmd.sequencer.getTrackInfos();
        repl.ui.openExtension(noteFlow, 'melody', {trackId:tracks[melodyTrack].trackId});
        repl.ui.openExtension(noteFlow, 'bass', {trackId:tracks[bassTrack].trackId});
        playLoopParts({
            main:prepareLoopPart(melodyTrack, 'cegeg4e4'),
            bass:prepareLoopPart(bassTrack, '>l2cg')
        }, 120);
    }
}
