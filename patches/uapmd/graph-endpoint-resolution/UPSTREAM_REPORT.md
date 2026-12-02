# Allow built-in nodes in track graph connection commands

Load a DAG containing an instrument routed through a `webaudio:GainNode`, then call `connectTrackGraph` with another instrument as the source and the built-in gain's node ID as the target. The command reports “A plug-in graph endpoint no longer exists” even though the gain is present. Undo can encounter the same failure when it reconnects an edge to a built-in node.

In revision `277aa85468795267d6cf64953af587ea18c7f653`, `TimelineFacadeImpl::applyGraphConnectionState` handles a `Plugin` endpoint by searching only the track's ordered plug-in instances. FullDAG also uses that endpoint type for built-in nodes. The graph's `getNode` can locate either kind by node ID. A plug-in supplies its current instance ID, while a built-in node can retain `-1` and be connected by node ID. The graph can continue to validate the connection through its existing checks.
