// The player's patch, effect or drum kit browser as a loop. Loading only defines functions.
(() => {
    // Hands each selection to `apply` and answers it; its error goes back to the player,
    // which shows it. True when the browser was closed.
    function handle(events, apply) {
        for (const event of events) {
            if (event.kind === 'closed') {
                if (event.error) throw new Error(event.error);
                return true;
            }
            let error;
            try {
                apply(event);
            } catch (e) {
                error = e instanceof Error ? e.message : String(e);
            }
            repl.patchBrowser.answer(error);
        }
        return false;
    }

    // Opens the browser with `options` (repl.patchBrowser.open's) and hands each
    // selection to `apply`. Returns when the browser is closed.
    function run(options, apply) {
        repl.patchBrowser.open(options);
        for (;;) {
            repl.processEvents();
            if (handle(repl.patchBrowser.poll(), apply)) return;
        }
    }

    // As run, but returns at once: a task hands the selections to `apply` while frames go
    // on, until the browser is closed. A later start takes the place of this one.
    const task = 'builtin.browser';
    function start(options, apply) {
        repl.patchBrowser.open(options);
        repl.tasks.every(task, 20, () => {
            let closed = true;
            try { closed = handle(repl.patchBrowser.poll(), apply); }
            finally { if (closed) repl.tasks.cancel(task); }
        });
    }

    return {run, start};
})();
