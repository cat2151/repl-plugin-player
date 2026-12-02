# Request for realtime signal graph activity observations

Could UAPMD expose read-only activity callbacks at the graph routing boundaries?
For audio, graph inputs and node outputs can serve all outgoing connections from
the same source bus. The mixer also needs to expose the post-panner track outputs
and the Master or Main Mix buffers that feed the device. For UMP, a callback
after each append can report which authored connection received events after
group selection. Serial graph listeners need the receiving plugin identity.

Passing borrowed buffers, track identity and a reader slot lets the client
collect a peak or activity flag on the worker without copying the block.
The observer lifetime should cover any outstanding audio-worker jobs.
