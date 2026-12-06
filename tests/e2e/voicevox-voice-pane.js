// `voicevox-voice-pane`: a phrase is sung by the singer its `character` and `style` name,
// one naming none is an error, a phrase on a track number past the last track adds tracks
// up to it, `replace` leaves only the new phrase where phrases overlap, and singing brings
// the Timeline tab to the front, and a click in the singer pane sings the caret's cell again
// in the clicked voice. The run is Rust (`src/gui/voicevox_pane/voicevox_regression.rs`); it calls these
// function cells by title. Test-owned: the built-in snippets' contents are not expectations.

// %% tracks
() => uapmd.sequencer.getTrackInfos().length

// %% sing
({track, character, style, replace}) => {
    repl.ui.showPane('timeline');
    uapmd.sequencer.stopPlayback();
    include('builtin/lib/voicevox.js').play('ggeefedcどんぐりころころ', {
        track, measure: 1, querySpeaker: 6000, character, style, replace
    });
}

// %% sung
// The track's audio clips once the phrase is placed and playing; null before.
({track}) => {
    const info = uapmd.sequencer.getTrackInfos()[track];
    if (!info || !uapmd.timeline.getState().isPlaying) return null;
    const clips = uapmd.timeline.getClips(info.trackId)
        .filter(clip => clip.clipType === 'audio')
        .map(clip => clip.filepath);
    return clips.length ? {tracks: uapmd.sequencer.getTrackInfos().length, clips} : null;
}

// %% pane
// The editor's cell for the pane's click: the last track, which the phrases above added.
{
    uapmd.sequencer.stopPlayback();
    include('builtin/lib/voicevox.js').play('ggeefedcどんぐりころころ', {
        track: uapmd.sequencer.getTrackInfos().length - 1, measure: 1, querySpeaker: 6000,
        character: '四国めたん', style: 'ノーマル', replace: true
    });
}
