#pragma once
#include <future>

// UAPMD posts plugin-state callbacks to the control thread, including during
// capture for undo. Use the same wait as the project save/load bridge.
template <class T>
static T wait_for_preview_track(std::future<T>& future) {
    while (future.wait_for(std::chrono::milliseconds(0)) != std::future_status::ready) {
        remidy::EventLoop::processQueuedTasks();
        std::this_thread::sleep_for(std::chrono::milliseconds(2));
    }
    return future.get();
}

using PreviewTrackResult = std::pair<int32_t, std::string>;

static int32_t preview_track_result(std::future<PreviewTrackResult>& future) {
    auto [index, error] = wait_for_preview_track(future);
    if (index < 0 || !error.empty())
        throw std::runtime_error(error.empty() ? "Preview track operation failed" : error);
    return index;
}

static std::vector<int32_t> bypassed_preview_plugins(uapmd::SequencerEngine& engine, int32_t index) {
    std::vector<int32_t> bypassed;
    for (auto id : engine.tracks().at(index)->orderedInstanceIds())
        if (auto* instance = engine.getPluginInstance(id); instance && instance->bypassed())
            bypassed.push_back(id);
    return bypassed;
}

// A DAG stores its edges by node ID. A minted track has new plugin node IDs,
// so use the graph loader's slot-based endpoint format for those edges.
static void remap_preview_graph(uapmd::ProjectTrackFragment& fragment) {
    auto& bytes = fragment.graphBytes;
    auto graph = choc::json::parse(std::string_view(reinterpret_cast<const char*>(bytes.data()), bytes.size()));
    const auto connections = graph["connections"];
    if (!connections.isArray() || connections.size() == 0) return;
    auto remapped = choc::value::createEmptyArray();
    for (const auto edge : connections) {
        auto connection = choc::value::Value(edge);
        for (const auto end : {"source", "target"}) {
            const auto endpoint = edge[end];
            const auto nodeId = endpoint["node_id"].getWithDefault<std::string>("");
            if (nodeId.empty()) continue;
            const auto plugin = std::find_if(fragment.plugins.begin(), fragment.plugins.end(),
                [&nodeId](const auto& plugin) { return plugin.nodeId == nodeId; });
            if (plugin == fragment.plugins.end()) continue;
            auto bySlot = choc::value::Value(endpoint);
            bySlot.setMember("node_id", "");
            bySlot.setMember("plugin_index", static_cast<int32_t>(plugin - fragment.plugins.begin()));
            connection.setMember(end, bySlot);
        }
        remapped.addArrayElement(connection);
    }
    graph.setMember("connections", remapped);
    const auto serialized = choc::json::toString(graph);
    bytes.assign(serialized.begin(), serialized.end());
}

static choc::value::Value copy_preview_track(uapmd::SequencerEngine& engine, int32_t index) {
    auto& timeline = engine.timeline();
    const auto bypassed = bypassed_preview_plugins(engine, index);
    const auto& sourceIds = engine.tracks().at(index)->orderedInstanceIds();
    std::vector<size_t> bypassedSlots;
    for (auto id : bypassed)
        bypassedSlots.push_back(std::find(sourceIds.begin(), sourceIds.end(), id) - sourceIds.begin());
    const bool trackBypassed = engine.tracks().at(index)->bypassed();

    using Capture = std::pair<std::optional<uapmd::ProjectTrackFragment>, std::string>;
    auto captured = std::make_shared<std::promise<Capture>>();
    auto capture = captured->get_future();
    timeline.captureTrackFragment(index, [captured](auto fragment, auto error) {
        captured->set_value({std::move(fragment), std::move(error)});
    });
    auto [fragment, error] = wait_for_preview_track(capture);
    if (!fragment) throw std::runtime_error(error.empty() ? "Could not capture input track" : error);
    fragment->clips.clear();
    if (fragment->graphType == "urn:uapmd-graph:common/graph/dag/v1" && !fragment->graphBytes.empty())
        remap_preview_graph(*fragment);

    auto attached = std::make_shared<std::promise<PreviewTrackResult>>();
    auto attach = attached->get_future();
    timeline.attachTrackFragment(*fragment, {.includeClips = false}, [attached](int32_t track, auto error) {
        attached->set_value({track, std::move(error)});
    });
    const auto output = preview_track_result(attach);
    auto& outputTrack = *engine.tracks().at(output);
    // Track fragments reset host bypass flags when publishing the new instances.
    outputTrack.bypassed(trackBypassed);
    const auto& outputIds = outputTrack.orderedInstanceIds();
    for (auto slot : bypassedSlots)
        engine.getPluginInstance(outputIds.at(slot))->bypassed(true);
    return choc::value::createString(timeline.tracks().at(output)->referenceId());
}

static void commit_preview_track(uapmd::SequencerEngine& engine, int32_t index) {
    auto& timeline = engine.timeline();
    const auto bypassed = bypassed_preview_plugins(engine, index);
    auto& track = *engine.tracks().at(index);
    const bool trackBypassed = track.bypassed();
    // Record the bypass flags after the track addition so redo also restores them.
    track.bypassed(false);
    for (auto id : bypassed) engine.getPluginInstance(id)->bypassed(false);
    auto recorded = std::make_shared<std::promise<PreviewTrackResult>>();
    auto record = recorded->get_future();
    timeline.recordTrackAddition(index, uapmd::ProjectMutationOrigin::User, [recorded](int32_t track, auto error) {
        recorded->set_value({track, std::move(error)});
    });
    preview_track_result(record);
    if (trackBypassed && !engine.commands().setTrackBypassed(index, true))
        throw std::runtime_error("Could not restore track bypass");
    for (auto id : bypassed)
        if (!engine.commands().setPluginBypassed(id, true))
            throw std::runtime_error("Could not restore plugin bypass");
}
