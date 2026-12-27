// %% @text name_try_track_overview
// @search track overview all tracks notes measures loop トラック 一覧 全体 小節 ループ
{
    const view = 'builtin/track-overview';
    repl.ui.enableExtension(view);
    const melodyTrack = 0;
    const padTrack = 1;
    const bassTrack = 2;
    const tracks = include('builtin/lib/tracks.js');
    const demo = include('builtin/lib/tutorial.js');
    const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
    demo.reset();
    tracks.ensure(bassTrack);
    demo.prepareInstrument({track:melodyTrack, format:'CLAP', plugin:'Surge XT',
        patch:'patches_factory/Templates/Init Saw.fxp'});
    demo.prepareInstrument({track:padTrack, format:'CLAP', plugin:'Six Sines'});
    demo.prepareInstrument({track:bassTrack, format:'CLAP', plugin:'Surge XT',
        patch:'patches_factory/Basses/Attacky.fxp'});
    // Eight measures each.
    playLoopParts({
        melody: prepareLoopPart(melodyTrack, 'l4 cdeg ecd2 efga gfe2 cdeg <c>gec agfe dec2'),
        pad: prepareLoopPart(padTrack, 'l1 eabe eabe'),
        bass: prepareLoopPart(bassTrack, '>l1 cfgc cfgc')
    }, 120);
    repl.ui.openExtension(view, 'track-overview');
}
