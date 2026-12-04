// %% @text name_try_change_voicevox
// @search voicevox singer voice character style zundamon 歌い手 声 キャラ スタイル ずんだもん 歌唱
{
    const view = 'builtin/voicevox';
    if (repl.ui.enableExtension(view, {
        title: repl.text('voicevox_voice_restart_title'),
        text: repl.text('voicevox_voice_restart_text')
    })) {
        repl.ui.openExtension(view, 'voicevox');
    }
}
