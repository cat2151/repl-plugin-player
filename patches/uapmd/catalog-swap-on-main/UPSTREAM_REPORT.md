# Draft: the plugin host's catalog is cleared and refilled on the scan worker

Not sent.

At UAPMD `421d850a58356ca24a50588f7e870b13533704ab`, `AppModel::performPluginScanning` runs on
a worker thread and, on success, calls `pluginHost()->reloadPluginCatalogFromCache()` there.
`RemidyAudioPluginHost` clears `scanning->catalog()` and fills it again by a fast scan, which
took over a second with 17 CLAP and 7 VST3 plugins. Nothing guards the catalog, so
`pluginCatalogEntries()` or `createPluginInstance()` on the main thread meanwhile sees an
empty or partly filled vector while it is being changed.

The app-local patch fills the catalog of a separate `PluginScanTool` and moves it into the
host in a task on the main thread. The replaced catalog stays alive, because
`PluginInstancing` keeps a pointer to its entry. Doing the same upstream would replace the
patch.
