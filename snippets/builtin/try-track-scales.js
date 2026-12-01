// %% @text name_try_track_scales
// @search midi pitch class key scale track visualizer MIDI 音名 調 スケール 可視化
{
    const view = 'builtin/track-scales';
    if (repl.ui.enableExtension(view, {
        title:repl.text('track_scales_restart_title'),
        text:repl.text('track_scales_restart_text')
    })) {
        repl.ui.openExtension(view, 'track-scales');
    }
}
