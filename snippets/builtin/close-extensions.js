// %% @text name_close_extensions
{
    for (const { view, instance, closable } of repl.ui.listExtensionPanes()) {
        if (closable) {
            repl.ui.closeExtension(view, instance);
        }
    }
}
