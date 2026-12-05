// %% @text name_try_pattern_song
// @search pattern song list lane arrange drop step sequencer パターン ソング 曲 並べる レーン ドロップ ステップ シーケンサー
{
    const views = ['builtin/song', 'builtin/pattern-list', 'builtin/step-sequencer'];
    for (const view of views) repl.ui.enableExtension(view);
    const patternTrack = 0;
    const demo = include('builtin/lib/tutorial.js');
    demo.reset();
    const instrument = {format:'CLAP', plugin:'Surge XT', patch:'patches_factory/Templates/Init Saw.fxp'};
    demo.prepareInstrument({track:patternTrack, ...instrument});
    // A pattern made with `+` on any track sounds: the reset bypassed every track's instrument.
    const plugins = include('builtin/lib/plugins.js');
    const trackCount = uapmd.sequencer.getTrackInfos().length;
    for (let track = 0; track < trackCount; track++) {
        if (track === patternTrack) continue;
        const present = plugins.instrumentOn(track);
        if (present < 0) {
            demo.prepareInstrument({track, ...instrument});
        } else {
            demo.restoreBypassControls(present);
            uapmd.sequencer.setPluginBypassed(present, false);
        }
    }
    const trackId = include('builtin/lib/tracks.js').idOf(patternTrack);
    // The step sequencer edits the first clip over the measure, so only the audition may be there.
    for (const clip of uapmd.timeline.getClips(trackId)) {
        if (!uapmd.timeline.removeClip(clip.clipId))
            throw new Error(repl.text('snippet_14', {clipId:clip.clipId}));
    }
    uapmd.timeline.setTempo(120);
    const pitch = 60, sixteenth = 120, velocity = 100;
    const noteOn = (0x20900000 | pitch << 8 | velocity) >>> 0;
    const noteOff = (0x20800000 | pitch << 8) >>> 0;
    const firstPattern = 0, firstLane = 0;
    repl.patternSong.replace({
        patterns: [{trackId, events: [{tick:0, words:[noteOn]}, {tick:sixteenth, words:[noteOff]}]}],
        placements: [{pattern:firstPattern, lane:firstLane, measure:1}],
    });
    // Opened together, they stack in this order: the song over its patterns over the steps.
    repl.ui.openExtension(views[0], 'song');
    repl.ui.openExtension(views[1], 'patterns');
    repl.ui.openExtension(views[2], 'steps', {trackId, measure:1});
}
