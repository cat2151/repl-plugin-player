#pragma once

// While a `Scope` lives on a thread, `finishOfflineTrackRender` called on it leaves each
// plugin with the state the render left instead of loading the state saved at begin.
// The processing mode is still restored. For a caller that removes the instances or
// begins another render (which saves their state again) right after the finish.
namespace repl_render_skip_restore {

inline thread_local bool active = false;

struct Scope {
    Scope() { active = true; }
    ~Scope() { active = false; }
    Scope(const Scope&) = delete;
    Scope& operator=(const Scope&) = delete;
};

} // namespace repl_render_skip_restore
