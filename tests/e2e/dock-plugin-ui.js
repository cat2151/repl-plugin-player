// `dock-plugin-ui`: `showUI` of a real plug-in opens a pane instead of a window, and the
// pane follows the editor. The checks are Rust (`src/gui/dock/plugin_ui_regression.rs`);
// it runs these cells by title.

// %% show
// Track 0's instrument, whose instance id is the cell's value.
{
    const id = include('builtin/lib/plugins.js').instrumentOn(0);
    uapmd.instance(id).showUI();
    id;
}

// %% hide
uapmd.instance(include('builtin/lib/plugins.js').instrumentOn(0)).hideUI();

// %% dispose
uapmd.instance(include('builtin/lib/plugins.js').instrumentOn(0)).dispose();
