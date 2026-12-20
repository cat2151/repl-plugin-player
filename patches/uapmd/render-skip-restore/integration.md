# Skipping the plugin state reload at the end of a track render

`finishOfflineTrackRender` restores each rendered plugin by stopping it and loading the
state saved at begin (`restoreOfflineTrackPlugins`), then restores its processing mode.
For a plugin that reloads a model from its state (TONE3000), the reload holds the UI
thread for about 300 ms per finish. The app's track render (`render.finish` in
`uapmd-host/track_render_api.hpp`) renders a temporary track whose instances are taken
back right after the finish, or renders it again, and that begin saves the state again;
the reload is wasted work in both cases. Skipping it shortens such a finish to about 45 ms.
Before a render begun again it saves the whole reload. Before the instance is removed it
does not: TONE3000 then waits about as long while it is destroyed.

While a `repl_render_skip_restore::Scope` lives on the calling thread, the generated
`restoreOfflineTrackPlugins` leaves the state loop at its first iteration. The processing
mode is still restored, so a following begin records the realtime mode as before. Without
the scope (UAPMD's freeze, the begin failure path) the behaviour is unchanged.

Validated with UAPMD revision `421d850a58356ca24a50588f7e870b13533704ab`.

Order: the input is the signal-activity output (`target/shim/signal-activity/SequencerEngine.cpp`),
itself made from node-scope, evolve-graphs and dag-builtins in that order. The include line
must stay after `signal-activity/apply.cmake`. `apply.cmake` checks that the input is the
current `uapmd-engine` source before replacing it with `target/shim/render-skip-restore/SequencerEngine.cpp`,
so an earlier patch that stops producing that file fails configuration instead of being
skipped. The dependency checkout and the earlier outputs are left intact; configure
regenerates the output in a fresh checkout and on reconfigure, keeping its timestamp when
it is unchanged.

If the anchor (the state loop of `restoreOfflineTrackPlugins`) is missing or appears more
than once, configuration stops with the patch name, input, revision and this document.
Compare the loop in the upstream `SequencerEngine.cpp` with the signal-activity output
before updating the anchor.

Regression checks: `python -B patches/uapmd/render-skip-restore/test_generate.py` after
configuration (anchor, position before `loadStateSync` and the mode restore, idempotence,
drift), `python -B scripts/e2e.py buffer-render` (the rendered audio of a track render),
and `python -B scripts/e2e.py amen-break`.

Remove the patch, the include line and the scope in `track_render_api.hpp` together once
UAPMD's finish takes an option not to reload the state.

Upstream status is unreported. The draft is in [UPSTREAM_REPORT.md](UPSTREAM_REPORT.md).
