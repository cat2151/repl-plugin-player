# Signal Flow activity taps

The project graph needs actual buffer activity to distinguish a silent connection
from an instrument sustain, an effect tail, or a branch carrying no traffic.
The existing node observation context supplies the track and worker identity.
The generated sources expose the graph input and node output buffers, each
authored event connection after routing, and the mixer buffers that contribute
to the device. The regular audio graph and the serial DAG path expose the
event input at each receiving plugin. Rust reduces samples to peaks and reports
short event pulses. Audio buffers are borrowed for the duration of each tap.
The Master graph enters the same observation context when either the activity
observer or node-scope is active, so Master node taps work with Signal Flow hidden.

Validated with UAPMD revision `277aa85468795267d6cf64953af587ea18c7f653`.
CMake applies the patch after node-scope and generates the sources in
`target/shim/signal-activity`. Its inputs are regenerated on configure in a
fresh checkout and when reconfiguring an existing build. The dependency checkout
and node-scope sources are left intact. If an anchor or target source is missing,
configuration fails with the patch name, input path and revision. Inspect the
generated node-scope inputs and compare the processing and routing boundaries
before updating an anchor.

The regression checks include `python -B patches/uapmd/signal-activity/test_generate.py`
after configuration, `cargo test --release signal_graph`,
`cargo test --release graph_scopes::activity`, and
`python -B scripts/e2e.py timeline-view`. Setting `REPL_SIGNAL_ACTIVITY_TIMING=1`
for the timeline case adds an alternating capture on/off comparison to the session
log without applying a timing threshold. Remove the shim and adapt the
native bridge once UAPMD provides equivalent worker-safe read-only observations
of graph sources, routed events, and the mixer.

Upstream status is unreported. The draft is in [UPSTREAM_REPORT.md](UPSTREAM_REPORT.md).
