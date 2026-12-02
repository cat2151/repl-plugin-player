# Track graph endpoint resolution

UAPMD represents both plug-ins and built-in graph nodes as `Plugin` connection endpoints. The timeline command resolved those endpoints only through live plug-in instances. This rejected existing built-in nodes when connecting or replaying a connection through history. For example, Signal Flow could not connect a replacement instrument to the existing layer gain.

The shim looks up the endpoint node ID in the selected track graph. An actual plug-in supplies its current instance ID. A built-in node keeps the graph's `-1` instance ID. The graph still validates endpoint direction, buses and cycles.

CMake reads `TimelineFacadeMixer.cpp` from UAPMD and generates the replacement under `target/shim` on configure and when a watched input changes. The same generator runs for a clean checkout and an existing build cache. The dependency checkout is read-only. The source match was verified at UAPMD revision `277aa85468795267d6cf64953af587ea18c7f653`. If generation fails, inspect the reported source and revision, then check whether the upstream timeline command already resolves built-in nodes.

After a release build, run `target/release/repl-plugin-player.exe --lang en --script patches/uapmd/graph-endpoint-resolution/regression.js`. The test exercises connecting to a built-in gain, restoring its edge with Undo, removing it with Redo, and rejecting a genuinely missing endpoint.

Remove this directory and its CMake include once upstream supports these operations and the regression passes with the unmodified source. Upstream report status is unsent.
