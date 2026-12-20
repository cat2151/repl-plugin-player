// A string literal of the cell in the script editor, rewritten as its value changes.
// Loading only defines functions.
(() => {
    // of(value) returns write(next), which puts the literal of `next` in place of the one in
    // the editor: the one written last, or else one written before, which the editor's undo
    // brings back. They go to one call, so that one in the cell run last comes before any in
    // another copy of it. When none is found, the error is thrown from a task of its own, so
    // the caller goes on with the new value.
    function of(value) {
        const written = ["'", '"', '`'].map(quote => quote + value + quote);
        return next => {
            const quote = next.includes("'") ? '"' : "'";
            const literal = quote + next + quote;
            try { repl.editor.replace(written, literal); }
            catch (error) {
                repl.tasks.every('cell-literal', 10, () => { throw error; });
                return;
            }
            if (written.includes(literal)) written.splice(written.indexOf(literal), 1);
            written.unshift(literal);
        };
    }

    return {of};
})();
