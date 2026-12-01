# Request: per-stream monitoring mute for headless realtime runs

Our automation exercises live plugin processing on the same playback device and callback clock as the editor. We want to run it in the background while other applications keep playing. Sequencer-level mute changes the samples available to realtime observers, and the null backend changes callback pacing and device behavior.

Could UAPMD expose a playback-stream mute option for the Windows shared-mode backend, applied before a stream starts and when miniaudio replaces it during automatic rerouting? Our local implementation uses WASAPI `IAudioStreamVolume` as part of acquiring the render service, to keep the mute scoped to the stream and preserve device negotiation and DSP. An upstream option would let us remove our generated-source patch.
