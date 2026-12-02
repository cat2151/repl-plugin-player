#pragma once
#include <uapmd-app-model/uapmd-app-model.hpp>
#include "signal_activity.hpp"
#include <unordered_map>

using GraphScopeRecord = void (*)(const void*, const void*, const void*, size_t, uint32_t, uint64_t);
using GraphScopeMidi = void (*)(const void*, const uint32_t*, size_t, size_t, uint64_t);
using GraphScopeFinish = void (*)(const void*, uint64_t);
using GraphScopeOwner = void (*)(const void*);

struct GraphScopeCallbacks {
    GraphScopeRecord record;
    GraphScopeMidi midi;
    GraphActivityAudio activity_audio;
    GraphActivityEvents activity_events;
    GraphScopeFinish finish;
    GraphScopeOwner retain;
    GraphScopeOwner release;
};

struct GraphScopeBinding {
    const char* track_id;
    const char* node_id;
    const char* midi_node_id;
    uint32_t bus;
    uint32_t input;
    uint32_t activity;
    const void* capture;
};

// Binds project addresses on the control thread. The coordinator reads an immutable
// snapshot, so neither reference counting nor the route lookup touches project state in DSP.
class GraphScopeMonitor final : public uapmd::AudioProcessingEventHandler, public repl_node_scope::Observer,
                                public repl_signal_activity::Observer {
    struct Request {
        std::string track_id;
        std::string node_id;
        std::string midi_node_id;
        uint32_t bus;
        bool input;
        uint32_t activity;
        std::shared_ptr<const void> capture;
    };
    struct Route {
        const uapmd::SequencerTrack* track;
        std::string node_id;
        std::string midi_node_id;
        uint32_t bus;
        bool input;
        std::shared_ptr<const void> capture;
    };
    struct Routes {
        GraphScopeCallbacks callbacks{};
        std::vector<Route> tracks;
        std::vector<Route> nodes;
        std::unordered_map<const uapmd::SequencerTrack*, std::shared_ptr<const void>> activity;
    };

    uapmd::SequencerEngine& engine;
    uapmd::RtSnapshotPublisher<Routes, repl_node_scope::reader_count> published;
    std::vector<Request> requests;
    GraphScopeCallbacks callbacks{};
    uint64_t next_sample{};
    uint64_t block_start{};

public:
    explicit GraphScopeMonitor(uapmd::SequencerEngine& engine) : engine(engine) {
        engine.addAudioProcessingEventHandler(*this);
    }
    // Keep the monitor and its snapshots alive until the engine has joined all workers.
    void detach() {
        repl_signal_activity::active.store(nullptr, std::memory_order_release);
        repl_node_scope::active.store(nullptr, std::memory_order_release);
        engine.removeAudioProcessingEventHandler(*this);
    }

    void bind(const GraphScopeBinding* bindings, size_t size, const GraphScopeCallbacks& nextCallbacks) {
        std::vector<Request> next;
        next.reserve(size);
        for (size_t i = 0; i < size; ++i) {
            const auto& binding = bindings[i];
            nextCallbacks.retain(binding.capture);
            auto capture = std::shared_ptr<const void>(binding.capture, nextCallbacks.release);
            next.push_back({binding.track_id, binding.node_id ? binding.node_id : "",
                            binding.midi_node_id ? binding.midi_node_id : "",
                            binding.bus, binding.input != 0, binding.activity, std::move(capture)});
        }
        auto routes = resolve(next, nextCallbacks);
        published.publish(std::move(routes));
        requests = std::move(next);
        callbacks = nextCallbacks;
        // A MIDI reference is read at a plugin's event input, also for track outputs.
        const bool observingNodes = std::ranges::any_of(requests, [](const auto& request) {
            return request.activity || !request.node_id.empty() || !request.midi_node_id.empty();
        });
        repl_node_scope::active.store(observingNodes ? this : nullptr, std::memory_order_release);
        const bool observingActivity = std::ranges::any_of(requests, [](const auto& request) {
            return request.activity != 0;
        });
        repl_signal_activity::active.store(observingActivity ? this : nullptr, std::memory_order_release);
    }

    void tracksChanged() {
        if (!requests.empty()) published.publish(resolve(requests, callbacks));
    }

    bool supportsParallelTrackProcessing() const noexcept override { return true; }

    void beforeTrackProcess(const uapmd::TrackAudioProcessingEvent& event) noexcept override {
        if (event.frame_count <= 0 || engine.offlineRendering()) return;
        if (event.track_index == 0) {
            block_start = next_sample;
            next_sample += static_cast<uint64_t>(event.frame_count);
        }
    }

    void afterTrackProcess(const uapmd::TrackAudioProcessingEvent& event) noexcept override {
        if (event.frame_count <= 0 || engine.offlineRendering()) return;
        const auto routes = published.protect(repl_node_scope::output_reader);
        for (const auto& route : routes->tracks) {
            if (route.track != &event.track) continue;
            captureBus(route, event.context, event.frame_count, routes->callbacks.record);
            // The graph, and with it the MIDI reference, has already run for this block.
            if (!route.midi_node_id.empty()) routes->callbacks.finish(route.capture.get(), block_start);
        }
    }

    void nodeAudio(const uapmd::SequencerTrack& track, size_t reader, const std::string& node,
                   uapmd::AudioProcessContext& context, bool input) noexcept override {
        const auto routes = published.protect(reader);
        const auto midi = [&](const Route& route) {
            if (!input || route.track != &track || route.midi_node_id != node || context.frameCount() <= 0) return;
            auto& events = context.eventIn();
            routes->callbacks.midi(route.capture.get(), static_cast<const uint32_t*>(events.getMessages()),
                events.position() / sizeof(uint32_t), static_cast<size_t>(context.frameCount()), block_start);
        };
        for (const auto& route : routes->tracks) midi(route);
        for (const auto& route : routes->nodes) {
            midi(route);
            if (route.track == &track && route.node_id == node && route.input == input)
                captureBus(route, context, context.frameCount(), routes->callbacks.record);
        }
    }

    void finishGraph(const uapmd::SequencerTrack& track, size_t reader) noexcept override {
        const auto routes = published.protect(reader);
        for (const auto& route : routes->nodes)
            if (route.track == &track && !route.midi_node_id.empty())
                routes->callbacks.finish(route.capture.get(), block_start);
    }

    void audio(const uapmd::SequencerTrack* track, size_t reader, const char* node, uint32_t source,
               uapmd::AudioProcessContext& context) noexcept override {
        const auto routes = published.protect(reader);
        if (const auto it = routes->activity.find(track); it != routes->activity.end())
            observeSignalAudio(routes->callbacks.activity_audio, it->second.get(), node, source, context);
    }

    void events(const uapmd::SequencerTrack& track, size_t reader, uint32_t source, int64_t id,
                remidy::EventSequence& events, size_t offset, uint8_t group, int32_t frames) noexcept override {
        if (frames <= 0) return;
        const auto routes = published.protect(reader);
        if (const auto it = routes->activity.find(&track); it != routes->activity.end()) {
            const auto* bytes = static_cast<const uint8_t*>(events.getMessages()) + offset;
            routes->callbacks.activity_events(it->second.get(), source, id,
                reinterpret_cast<const uint32_t*>(bytes), (events.position() - offset) / sizeof(uint32_t),
                static_cast<size_t>(frames), group);
        }
    }

private:

    void captureBus(const Route& route, uapmd::AudioProcessContext& context,
                    int32_t frames, GraphScopeRecord callback) const noexcept {
        const auto busCount = route.input ? context.audioInBusCount() : context.audioOutBusCount();
        if (frames <= 0 || route.bus >= static_cast<uint32_t>(busCount)) return;
        const auto bus = static_cast<int32_t>(route.bus);
        const auto channels = route.input ? context.inputChannelCount(bus) : context.outputChannelCount(bus);
        if (channels <= 0) return;
        const bool wide = context.masterContext().audioDataType() == remidy::AudioContentType::Float64;
        const auto buffer = [&](uint32_t channel) -> const void* {
            if (route.input) {
                if (wide) return context.getDoubleInBuffer(bus, channel);
                return context.getFloatInBuffer(bus, channel);
            }
            if (wide) return context.getDoubleOutBuffer(bus, channel);
            return context.getFloatOutBuffer(bus, channel);
        };
        const auto* left = buffer(0);
        const auto* right = channels > 1 ? buffer(1) : left;
        if (left && right)
            callback(route.capture.get(), left, right, static_cast<size_t>(frames), wide, block_start);
    }

    std::unique_ptr<Routes> resolve(const std::vector<Request>& requested, const GraphScopeCallbacks& callbacks) {
        auto result = std::make_unique<Routes>();
        result->callbacks = callbacks;
        if (requested.empty()) return result;
        const auto& tracks = engine.tracks();
        for (const auto& request : requested) {
            if (request.activity >= 2) {
                auto* track = request.activity == 2 ? engine.masterTrack() : nullptr;
                if (track || request.activity == 3) result->activity.emplace(track, request.capture);
                continue;
            }
            const uapmd::SequencerTrack* track = nullptr;
            // Signal Flow has no project track reference ID for the Master.
            if (request.track_id.empty() && !request.node_id.empty()) {
                track = engine.masterTrack();
            } else {
                const auto index = engine.timeline().trackIndexForReferenceId(request.track_id);
                if (index >= 0 && static_cast<size_t>(index) < tracks.size()) track = tracks[index];
            }
            if (!track) continue;
            if (request.activity == 1) {
                result->activity.emplace(track, request.capture);
                continue;
            }
            auto* routes = request.node_id.empty() ? &result->tracks : &result->nodes;
            routes->push_back({track, request.node_id, request.midi_node_id,
                              request.bus, request.input, request.capture});
        }
        return result;
    }
};
