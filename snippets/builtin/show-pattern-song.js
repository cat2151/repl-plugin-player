// @search song pattern list step sequencer layout ソング パターン ステップシーケンサー レイアウト
{
    const panes = [
        ['builtin/song', 'song'],
        ['builtin/pattern-list', 'patterns'],
        ['builtin/step-sequencer', 'steps'],
    ];
    const openPanes = repl.ui.listExtensionPanes();
    for (const [view, instance] of panes) {
        if (openPanes.some(pane => pane.view === view)) continue;
        repl.ui.enableExtension(view);
        repl.ui.openExtension(view, instance);
    }
}
