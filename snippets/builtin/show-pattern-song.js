// @search song pattern list sequencer layout ソング パターン シーケンサー レイアウト
{
    const panes = [
        ['builtin/song', 'song'],
        ['builtin/pattern-list', 'patterns'],
        ['builtin/pattern-sequencer', 'sequencer'],
    ];
    const openPanes = repl.ui.listExtensionPanes();
    for (const [view, instance] of panes) {
        if (openPanes.some(pane => pane.view === view)) continue;
        repl.ui.enableExtension(view);
        repl.ui.openExtension(view, instance);
    }
}
