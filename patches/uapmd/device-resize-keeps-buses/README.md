# Track contexts survive a device size change

UAPMD `421d850a58356ca24a50588f7e870b13533704ab` rebuilds the track contexts in
`RealtimeSequencer::reconfigureAudioDevice` with `configureMainBus(..., bufferSize)`. After
the first rendered block, `sequencer->data().tracks` points at one of each track's pump ring
slots, so the call rebuilds that slot only. The slot loses its auxiliary buses (Surge XT has
a side-chain input and scene outputs) and its capacity becomes the requested size, while the
engine and the plugins keep the 8192-frame block capacity. A later block rendered into that
slot is written past its buffers: the process ends with `0xC0000374` or `0xC0000005`.

The engine allocates every context with its own block capacity and clamps each block to it,
so no context needs a rebuild. The generated source removes the loop. The device period, the
dispatcher and the engine's channel counts are still updated. A size above 8192 frames is
still clamped by the engine.

`uapmd-host/CMakeLists.txt` includes `apply.cmake` after `master-scope`. Configure reads
`target/shim/master-scope/RealtimeSequencer.cpp` and writes
`target/shim/device-resize-keeps-buses/RealtimeSequencer.cpp`, replacing the former in the
`uapmd-engine` sources; the checkout is never modified. Fresh checkouts and existing caches
follow the same path. A missing anchor, or the input not being in the target sources (wrong
include order or `master-scope` removed), stops configuration with the patch, file,
condition, upstream revision and this document. Inspect upstream changes before updating the
anchors; do not bypass the check. If `master-scope` is removed, read the upstream file
directly instead.

Run `python -B patches/uapmd/device-resize-keeps-buses/test_generate.py` and, after
`cargo build --release`, `python -B patches/uapmd/device-resize-keeps-buses/check_resize.py`.
The second plays `resize.js` in fresh CLI processes on the muted real device, changing the
size before each of six plays. Without the patch every run crashed (4 of 4).

Remove the include and this directory when upstream no longer rebuilds contexts here, or
rebuilds every ring slot with its buses. Report status: **未報告**; draft:
[UPSTREAM_REPORT.md](UPSTREAM_REPORT.md).
