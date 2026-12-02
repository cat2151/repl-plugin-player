#pragma once
#include "../node-scope/observer.hpp"

namespace repl_signal_activity {
// Node-scope already establishes the track identity and worker slot for both
// serial and parallel processing. The mixer runs on the coordinator.
struct Observer {
    virtual void audio(const uapmd::SequencerTrack*, size_t, const char*, uint32_t,
                       uapmd::AudioProcessContext&) noexcept = 0;
    virtual void events(const uapmd::SequencerTrack&, size_t, uint32_t, int64_t,
                        remidy::EventSequence&, size_t, uint8_t, int32_t) noexcept = 0;
};
inline std::atomic<Observer*> active{};

enum AudioSource : uint32_t { input, node, output };
enum EventSource : uint32_t { serialInput, connection, serialOutput };

inline void graphAudio(const uapmd_graph::AudioPluginGraph* graph, AudioSource source, uapmd::AudioProcessContext& context,
                       const char* nodeId = nullptr) noexcept {
    const auto& current = repl_node_scope::current;
    if (current.track && current.graph == graph)
        if (auto* observer = active.load(std::memory_order_acquire))
            observer->audio(current.track, current.reader, nodeId, source, context);
}

inline void event(const uapmd_graph::AudioPluginGraph* graph, EventSource source, int64_t id, remidy::EventSequence& events,
                  int32_t frames, size_t offset, uint8_t group = 0xff) noexcept {
    const auto& current = repl_node_scope::current;
    if (current.track && current.graph == graph && events.position() > offset)
        if (auto* observer = active.load(std::memory_order_acquire))
            observer->events(*current.track, current.reader, source, id, events, offset, group, frames);
}

inline void mixer(const uapmd::SequencerTrack* track, uapmd::AudioProcessContext& context) noexcept {
    if (auto* observer = active.load(std::memory_order_acquire))
        observer->audio(track, repl_node_scope::output_reader, nullptr, output, context);
}

inline int32_t master(bool realtime, const uapmd::SequencerTrack* track,
                      uapmd_graph::AudioPluginGraph& graph, uapmd::AudioProcessContext& context) {
    if (realtime && (active.load(std::memory_order_acquire) ||
                     repl_node_scope::active.load(std::memory_order_acquire)))
        return repl_node_scope::process(track, repl_node_scope::output_reader, graph, context);
    return graph.processAudio(context);
}
}
