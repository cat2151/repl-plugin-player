# The plugin host builds its new catalog aside and swaps it on the main thread

`AppModel` scans on a worker thread and ends by calling
`RemidyAudioPluginHost::reloadPluginCatalogFromCache()` there. That clears the catalog which
scripts list and instantiate from, then walks the plugin folders for over a second. A script
that ran meanwhile would see an empty catalog or race with the vector, so the app had to make
every evaluation wait for the end of the scan (1.7 to 3.3 s on the UI thread).

In the generated source, a reload off the main thread fills the catalog of a new
`PluginScanTool` and queues the swap for the main thread. Until the swap, the main thread
lists and instantiates from the old catalog, and the worker's own `pluginCatalogEntries()`
already gives the new one, as its report after the scan expects. A reload on the main thread
stays as upstream has it.

- The swap runs only where the main thread drains its task queue, so a script that walks the
  catalog by index without `repl.processEvents()` never sees it change.
- A replaced catalog is kept, because `PluginInstancing` holds a pointer to its entry. There
  is one per scan.
- Formats the application added are added to the new tool as well; the built-in ones are its own,
  so the worker never touches a format the main thread instantiates with.

Validated with UAPMD revision `421d850a58356ca24a50588f7e870b13533704ab`.

Order: the input is the catalog-cache-startup output (`target/shim/catalog-cache-startup/`,
header and source), so the include line must stay after `catalog-cache-startup/apply.cmake`.
`apply.cmake` checks that the input is the current `uapmd-plugin-hosting` source before
replacing it with `target/shim/catalog-swap-on-main/RemidyAudioPluginHost.cpp`. The
dependency checkout and the earlier output are left intact; configure regenerates the output
in a fresh checkout and on reconfigure, keeping its timestamp when it is unchanged.

If an anchor (in `pluginCatalogEntries`, `reloadPluginCatalogFromCache`, the header include or
the class) is missing or appears more than once, configuration stops with the patch name,
input, revision and this document. Compare the upstream `RemidyAudioPluginHost` with the
catalog-cache-startup output before updating the anchors: no code that runs on a worker may
change `scanning->catalog()`.

Regression checks: `python -B patches/uapmd/catalog-swap-on-main/test_generate.py` after
configuration (anchors, drift), `python -B scripts/e2e.py patch-select-time` (a patch
selected during the scan does not wait, and the scan ends after it), and
`python patches/uapmd/clap-catalog-complete/regression.py` (a scan still brings a new bundle
into the host's catalog).

Remove the patch and the include line once UAPMD replaces the host's catalog on the main
thread, or guards it.

Upstream status is unreported. The draft is in [UPSTREAM_REPORT.md](UPSTREAM_REPORT.md).
