// %% @text name_try_event_list
// @search event list midi clip ump track loop イベント リスト トラック ループ
{
    const view = 'builtin/event-list';
    repl.ui.enableExtension(view);
    const loopTrack = 0;
    const demo = include('builtin/lib/tutorial.js');
    const {prepareLoopPart, playLoopParts} = include('builtin/lib/loop.js');
    demo.reset();
    demo.prepareInstrument({track:loopTrack, format:'CLAP', plugin:'Surge XT',
        patch:'patches_factory/Templates/Init Saw.fxp'});
    const tracks = uapmd.sequencer.getTrackInfos();
    repl.ui.openExtension(view, 'events', {trackId:tracks[loopTrack].trackId});
    playLoopParts({main:prepareLoopPart(loopTrack, 'cegeg4e4')}, 120);
}
