# Adding or removing a plugin keeps the other tracks sounding

`SequencerEngineImpl::addPluginToTrack` holds a `StructureMutationGuard` from the change
of the track graph to the end of the callback. While a guard is held, `processAudio`
returns silence for every track. Inside it, `notifyPluginInstanceAdded` has
`TimelineFacadeImpl::pluginInstanceAdded` save the plugin's state and read the name and
value of every parameter. Six Sines takes about 3.3 s for that, so every other track is
silent for as long. `removePluginInstance` destroys the plugin inside its guard too, which took
up to 0.34 s for the installed instruments.

The generated source reconfigures the mix buses first, gives the guard up for the
listeners, and takes it again for what follows. The listeners read the new instance on the
control thread while the audio thread may process it, as a state or parameter read of any
playing instance does. When an outer guard is held (a project load), the engine stays
silent as before.

A removed node leaves the graph under the guard, and `deletePluginInstance` runs after the
guard, when no audio block can reach the plugin. Removing a whole track
(`SequencerEngineImpl::removeTrack`) still destroys under its guard; the pads empty a track first.

The control thread is still busy for the whole time: this patch does not make the
creation or the destruction shorter. Why the parameter list is made at creation is in
`docs/adr/0022-parameter-value-sweeps.md`.

Validated with UAPMD revision `421d850a58356ca24a50588f7e870b13533704ab`.

Order: the input is the render-skip-restore output
(`target/shim/render-skip-restore/SequencerEngine.cpp`), so the include line must stay
after `render-skip-restore/apply.cmake`. `apply.cmake` checks that the input is the current
`uapmd-engine` source before replacing it with
`target/shim/plugin-change-keeps-audio/SequencerEngine.cpp`. The dependency checkout and the
earlier outputs are left intact; configure regenerates the output in a fresh checkout and
on reconfigure, keeping its timestamp when it is unchanged.

If an anchor (in `addPluginToTrack`, `removePluginInstance`, `appendPluginNode` or beside
`structure_mutation_depth_`) is missing, appears more
than once or is out of order, configuration stops with the patch name, input, revision and
this document. Compare these functions in the upstream `SequencerEngine.cpp` with the
render-skip-restore output before updating the anchors: everything that changes the graph,
the track's buses or the mix buses has to stay under the guard.

Regression checks: `python -B patches/uapmd/plugin-change-keeps-audio/test_generate.py` after
configuration (anchors, order, drift), and `python -B scripts/e2e.py pad-start`, whose
cell `hold the first pad while the others are made` records the master while every
installed instrument plugin is added, and the pads of the run before are removed.

Remove the patch and the include line once UAPMD notifies the listeners and destroys plugins outside the guard.

Upstream status is unreported. The draft is in [UPSTREAM_REPORT.md](UPSTREAM_REPORT.md).
