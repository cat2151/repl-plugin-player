// %% @text name_try_mascot
// @search mascot server zunda zundamon ずんだもん マスコット サーバー 拍 表示
// @text mascot_server_comment
{
    const view = 'builtin/mascot';
    if (repl.ui.enableExtension(view, {
        title: repl.text('mascot_restart_title'),
        text: repl.text('mascot_restart_text')
    })) {
        repl.ui.openExtension(view, 'mascot');
    }
}
