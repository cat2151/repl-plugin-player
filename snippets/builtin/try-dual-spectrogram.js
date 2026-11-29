// %% @text name_try_dual_spectrogram
// @search spectrogram spectrum time frequency piano track 0 1 loop init saw スペクトログラム スペクトル 周波数 ピアノ トラック ループ
{
    const spectrogram = 'builtin/spectrogram';
    if (repl.ui.enableExtension(spectrogram, {
        title:repl.text('dual_spectrogram_restart_title'),
        text:repl.text('dual_spectrogram_restart_text')
    })) {
        const melodyTrack = 0;
        const bassTrack = 1;
        const demo = include('builtin/lib/tutorial.js');
        const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
        demo.reset();
        if (uapmd.sequencer.getTrackInfos().length <= bassTrack) {
            const job = uapmd.sequencer.addTrack();
            if (job.state !== 'completed') throw new Error(repl.text('dual_spectrogram_track'));
        }
        const synths = [melodyTrack, bassTrack].map(track => demo.prepareInstrument({track,
            format:'CLAP', plugin:'Surge XT', patch:'patches_factory/Templates/Init Saw.fxp'}));
        const tracks = uapmd.sequencer.getTrackInfos();
        const output = (track, synth) => ({trackId:tracks[track].trackId, direction:'output', bus:0,
            nodeId:tracks[track].nodes.find(node => node.instanceId === synth.instanceId).nodeId});
        repl.ui.openExtension(spectrogram, 'melody', output(melodyTrack, synths[0]));
        repl.ui.openExtension(spectrogram, 'bass', output(bassTrack, synths[1]));
        playLoopParts({
            main:prepareLoopPart(melodyTrack, 'cegeg4e4'),
            bass:prepareLoopPart(bassTrack, '>l2cg')
        }, 120);
    }
}
