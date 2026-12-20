# Draft: an option for finishOfflineTrackRender not to reload the plugin state

Not sent.

At UAPMD `421d850a58356ca24a50588f7e870b13533704ab`, `finishOfflineTrackRender` always
calls `restoreOfflineTrackPlugins`, which stops each rendered instance and loads the
state saved by `beginOfflineTrackRender`. An application that renders a temporary track
and removes it right after the finish, or begins another render of it (which saves the
state again), pays for a reload it never uses. With TONE3000 as an effect the reload
takes about 300 ms of the main thread per finish, most of it inside the plugin waiting
for its own work.

The app-local patch skips the state loop while a thread-local scope is set by the caller
and still restores the processing mode. An upstream option on `finishOfflineTrackRender`
(for example a flag next to `canceled`) would replace the patch. Freezing keeps the
current behaviour.
