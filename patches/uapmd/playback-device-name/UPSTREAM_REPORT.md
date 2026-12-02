# Expose the opened playback endpoint name

Could `AudioIODevice` expose the name of its opened playback endpoint? An app displaying a signal graph can then name the actual device, including when the default is selected or an invalid index falls back to the default. The MiniAudio backend can query the opened endpoint with `ma_device_get_name` and expose the result alongside its sample rate and channel count.
