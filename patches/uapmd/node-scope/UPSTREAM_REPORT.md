# Request for realtime per-node audio observers

Could UAPMD expose a read-only observer for plugin input and output buffers?
We use `AudioProcessingEventHandler` for track output, and want to show the
audio entering and leaving a specific effect at the same sample position.
The two buffers are available at the plugin boundary, including after
the input buses have been assembled in a custom DAG.
For pitch-aligned scopes, we also read the Note On timestamps from the
instrument's event input. A graph-completion callback lets us associate those
events with audio taps from the same block regardless of processing order.

The app currently adds a local shim around these render points. An upstream
callback carrying track and node identity, direction and the current process
context would let us remove it. A callback that can run on the worker that
owns the track job preserves parallel track processing. It would help if
the callback contract also specified bypass, offline rendering, and when a
removed observer can be safely destroyed after an over-deadline batch.
