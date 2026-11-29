// %% @text name_set_multiple_instances
// @search multiple instances launch twice 多重起動 二重起動
{
    const allow = false;
    if (allow)
        repl.ui.dialog(repl.text('multiple_instances_allowed_title'),
            repl.text('multiple_instances_allowed_text'));
    repl.app.allowMultipleInstances(allow);
}
