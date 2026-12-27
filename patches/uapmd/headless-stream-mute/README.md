# Headless stream mute

UAPMD's public audio device exposes its render callback and playback controls. The WASAPI stream belongs to miniaudio, which can replace it when Windows changes the default output. A headless process, or the editor started with `--silent`, opts in before constructing the UAPMD model. The WASAPI command that acquires the render service zeros that stream's channel volumes before the stream can start. This command serves both initial open and automatic rerouting. An unsuccessful mute fails the stream setup, and headless playback requires the WASAPI backend.

The WASAPI stream volume belongs to one stream. Rendering, channel conversion and the real device clock run through the regular playback path. The output change applies to shared-mode UAPMD playback. Plugins which open independent audio streams are outside its scope.

## Applying and removing

Source baseline: UAPMD `277aa85468795267d6cf64953af587ea18c7f653` and miniaudio 0.11.25 (`9634bedb5b5a2ca38c1ee7108a9358a4e233f14d`). Apply after `playback-only-device`. CMake checks the generated UAPMD input and the active miniaudio header, then emits the replacement translation unit and implementation header into `target/shim/headless-stream-mute`. Reconfiguration applies the same transform on a fresh checkout or in an existing build cache. It leaves both dependency source trees intact.

If generation fails, inspect the file and anchor named in the configure error. Trace initial playback and reroute into the WASAPI service command before changing anchors. If startup fails, inspect the native diagnostic log for the backend and WASAPI error. Remove the patch when UAPMD exposes an equivalent pre-start stream control for both initial open and rerouting. At that point switch the Rust host loader to the upstream entry point and rerun the checks.

## Regression checks

- `python -B patches/uapmd/headless-stream-mute/test_generate.py` checks the transform against the local build inputs and checks rejection when its assumptions change.
- `python -B scripts/e2e.py sample stop scope-master` uses the realtime device, checks live signal, covers Stop and checks the master waveform. A failed WASAPI mute aborts stream setup before these cases can play.
- `python -B scripts/first-note-dropout-test.py` is the audible endpoint test, to run by arrangement when the output is available.

Upstream report status: unsent. See [draft](UPSTREAM_REPORT.md).
