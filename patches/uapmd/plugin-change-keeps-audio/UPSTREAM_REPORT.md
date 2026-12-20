# Draft: adding or removing a plugin silences every track for as long as the plugin takes

Not sent.

At UAPMD `421d850a58356ca24a50588f7e870b13533704ab`, `addPluginToTrack` calls
`notifyPluginInstanceAdded` inside its `StructureMutationGuard`. The timeline facade's
listener saves the state and walks every parameter (`parameterMetadataList()` and
`getParameterValue()`), and `processAudio` returns silence while the guard is held. With
Six Sines (2554 parameters) the walk takes about 3.3 s, so a note held on another track
drops out for that long.

The graph is already complete when the listeners are called. The app-local patch moves the
mix bus and output alignment reconfiguration before the notification, releases the guard
around the notification, and takes it again for `onTrackGraphChanged` and the callback.
Doing the same upstream would replace the patch. `publishPreparedTrack` notifies under its
guard too and was left as it is.

`removePluginInstance` also holds its guard while `removeNodeSimple` destroys the node, whose
delete callback destroys the plugin. That took 99% of the guarded time, up to 341 ms for one
instance. The patch collects the instance ids there and calls `deletePluginInstance` once the
guard is released.
