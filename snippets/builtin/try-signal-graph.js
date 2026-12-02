// %% @text name_try_signal_graph
// @search Signal Flow Routing ルーティングマップ シグナルフロー パッチベイ ノードビュー DAG 接続グラフ audio MIDI master mix 全トラック 信号経路 グラフ 配線
{
    const view = 'builtin/signal-graph';
    if (repl.ui.enableExtension(view, {
        title: repl.text('signal_graph_restart_title'),
        text: repl.text('signal_graph_restart_text')
    })) {
        repl.ui.openExtension(view, 'signal-graph');
    }
}
