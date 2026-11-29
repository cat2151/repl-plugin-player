#pragma once
#include <atomic>
#include <cstddef>
#include <string>
#include <uapmd-graph/uapmd-graph.hpp>

namespace uapmd { class SequencerTrack; }

namespace repl_node_scope {
// UAPMD admits at most 32 workers and one coordinator per batch. The track
// output observer uses a separate snapshot slot after the batch has joined.
inline constexpr size_t output_reader = 33;
inline constexpr size_t reader_count = output_reader + 1;

struct Observer {
    virtual void nodeAudio(const uapmd::SequencerTrack&, size_t reader, const std::string& node,
                           uapmd::AudioProcessContext&, bool input) noexcept = 0;
    virtual void finishGraph(const uapmd::SequencerTrack&, size_t reader) noexcept = 0;
};
inline std::atomic<Observer*> active{};

struct Processing {
    Observer* observer{};
    const uapmd::SequencerTrack* track{};
    const uapmd_graph::AudioPluginGraph* graph{};
    size_t reader{};
};
inline thread_local Processing current{};

// Both the coordinator's serial path and parallel jobs enter here. Offline
// renders and substituted graphs pass no project track.
inline int32_t process(const uapmd::SequencerTrack* track, size_t reader,
                       uapmd_graph::AudioPluginGraph& graph, uapmd::AudioProcessContext& context) {
    auto* observer = track ? active.load(std::memory_order_acquire) : nullptr;
    if (!observer && !current.observer)
        return graph.processAudio(context);
    const auto previous = current;
    current = {observer, track, &graph, reader};
    struct Restore {
        Processing previous;
        ~Restore() { current = previous; }
    } restore{previous};
    const auto status = graph.processAudio(context);
    if (observer && status == 0)
        observer->finishGraph(*track, reader);
    return status;
}

inline void tap(const uapmd_graph::AudioPluginGraph* graph, const std::string& node,
                uapmd::AudioProcessContext& context, bool input) noexcept {
    if (current.observer && current.graph == graph)
        current.observer->nodeAudio(*current.track, current.reader, node, context, input);
}
}
