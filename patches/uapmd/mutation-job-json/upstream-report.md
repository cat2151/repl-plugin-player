# Polling a running JavaScript mutation job throws

With UAPMD at `277aa85468795267d6cf64953af587ea18c7f653`, redo the creation of a track with a CLAP plugin through `uapmd.sequencer.redo()`. When plugin instantiation or state restoration is still running, the initial job reply can throw `Expected an object or array`. The history operation can still complete asynchronously.

`MutationJob::resultJson` starts as `"null"`, but `UapmdJSRuntime::mutationJobValue` reads it using `choc::json::parse`, which accepts only arrays and objects. Using `choc::json::parseValue` preserves the payload for completed jobs and lets running jobs return their job ID and state for polling.
