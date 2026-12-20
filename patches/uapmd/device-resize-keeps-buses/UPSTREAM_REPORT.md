# Changing the audio buffer size corrupts the heap after playback

Tested revision: `421d850a58356ca24a50588f7e870b13533704ab`. Not yet submitted.

`RealtimeSequencer::reconfigureAudioDevice` calls `configureMainBus(in, out, bufferSize)` on
each context in `sequencer->data().tracks`. `SequencerEngineImpl::processAudio` leaves those
pointers at the pump ring slot it dequeued last, so after playback the call rebuilds one slot
per track and not the others. That slot then has only a main bus, although
`ensureTrackBusConfiguration` had given it the plugin's auxiliary buses, and its capacity is
the device size rather than the engine's `kAudioBlockCapacityInFrames`.

To reproduce on Windows: create two instrument tracks (Surge XT and Six Sines), then repeat
stop, `reconfigureAudioDevice(-1, -1, 0, frames)` and play with 256, 1024, 256, 1024, 2048
and 512 frames. The process ended with `0xC0000374` or `0xC0000005` in every run.

Every context is already allocated with the engine's block capacity, and blocks are clamped to
it, so our local workaround removes the loop. Please consider the same, or resizing every ring
slot through the engine with its bus specs preserved.
