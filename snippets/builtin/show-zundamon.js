// @search timeline mascot voicevox zundamon singer layout タイムライン ずんだもん 描画 歌声 歌い手 レイアウト
{
    const panes = [
        ['builtin/mascot', 'mascot'],
        ['builtin/voicevox', 'voicevox'],
    ];
    for (const [view, instance] of panes) {
        repl.ui.enableExtension(view);
        repl.ui.openExtension(view, instance);
    }
    repl.ui.showPane('timeline');
}
