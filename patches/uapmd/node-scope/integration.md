# Plugin node audio observation

A track output observer sees the graph mix after processing. The scope reads
plugin buffers at the processing boundary of the project's realtime graphs.
The same positions cover bypass and both the serial and custom paths in the
DAG. Each live track job carries its project track identity and a reader slot,
which keeps observation lock-free and allocation-free during parallel processing.
An optional MIDI reference comes from a named plugin's event input on the same
track. The observer forwards the block timestamp and input UMP there and signals
graph completion so the scope can combine the MIDI with either audio tap in order.
A track output tap with the same reference combines it after the track has processed.

Validated against UAPMD `277aa85468795267d6cf64953af587ea18c7f653`.
CMake generates the sources under `target/shim/node-scope` on configure
after the existing note-monitor, DAG built-ins, and evolve-graphs shims.
Recloning the dependency or reusing the existing build cache runs the same
generation. The dependency checkout is read-only. A missing or duplicate
anchor or missing target source stops configuration and identifies the file,
revision, and this document. On failure, inspect the generated input, the
upstream render paths, and the worker job layout before adapting the patch.

Run `cargo build --release` and `python -B scripts/e2e.py scope-delay scope-panes`.
The Delay case compares two simultaneously drawn buffers with the same sample
position and verifies that bypass produces identical audio at both taps. It also
checks that both taps follow live notes and MIDI clip playback at different pitches.
Remove the patch and its CMake include when upstream exposes realtime node
input and output callbacks with track identity and worker-safe lifetimes.

Author report is drafted in [UPSTREAM_REPORT.md](UPSTREAM_REPORT.md).
