#pragma once
#include <algorithm>
#include <uapmd-graph/uapmd-graph.hpp>
#include "../patches/uapmd/playback-device-name/device_name.hpp"

namespace repl_signal_graph {
    using namespace uapmd_graph;
    using choc::value::createEmptyArray;
    using choc::value::createObject;

    // Directional endpoints as seen by FullDAG. Keep disabled bus indices.
    inline choc::value::Value widths(const std::vector<remidy::AudioBusConfiguration*>& buses) {
        auto result = createEmptyArray();
        for (auto* bus : buses)
            result.addArrayElement(static_cast<int32_t>(bus && bus->enabled() ? bus->channelLayout().channels() : 0));
        return result;
    }

    inline choc::value::Value ports(uapmd::SequencerEngine& engine, int32_t id) {
        auto* instance = engine.getPluginInstance(id);
        if (!instance) return {};
        const auto index = engine.findTrackIndexForInstance(id);
        auto* track = index == uapmd::kMasterTrackIndex ? engine.masterTrack()
            : (index >= 0 && static_cast<size_t>(index) < engine.tracks().size() ? engine.tracks()[index] : nullptr);
        auto* node = track ? track->graph().getPluginNode(id) : nullptr;
        if (!node) return {};
        auto* buses = instance->audioBuses();
        return createObject("", "nodeId", node->nodeId(),
            "inputs", buses ? widths(buses->audioInputBuses()) : createEmptyArray(),
            "outputs", buses ? widths(buses->audioOutputBuses()) : createEmptyArray(),
            "eventInput", buses && buses->hasEventInputs(),
            "eventOutput", buses && buses->hasEventOutputs(),
            "bypassed", instance->bypassed(), "group", static_cast<int32_t>(engine.getInstanceGroup(id)),
            "busy", engine.frozenTrackManager().isInstanceBusy(id));
    }

    inline choc::value::Value endpoint(AudioPluginGraph& graph, const AudioPluginGraphEndpoint& point) {
        auto result = createObject("", "bus", static_cast<int64_t>(point.bus_index));
        switch (point.type) {
            case AudioPluginGraphEndpointType::GraphInput: result.setMember("kind", "input"); break;
            case AudioPluginGraphEndpointType::GraphOutput: result.setMember("kind", "output"); break;
            case AudioPluginGraphEndpointType::Plugin:
                result.setMember("kind", "node");
                auto* plugin = point.node_id.empty() ? graph.getPluginNode(point.instance_id) : nullptr;
                result.setMember("id", plugin ? plugin->nodeId() : point.node_id);
                break;
        }
        return result;
    }

    template <class Buses>
    choc::value::Value enabledBuses(const Buses& buses, uint32_t* count) {
        auto result = createEmptyArray();
        for (size_t i = 0; i < buses.size(); ++i) {
            if (!buses[i] || !buses[i]->enabled()) continue;
            result.addArrayElement(static_cast<int64_t>(i));
            if (count) *count = std::max(*count, static_cast<uint32_t>(i + 1));
        }
        return result;
    }

    inline choc::value::Value track(uapmd::SequencerTrack& track, uint32_t inputs, uint32_t outputs,
                                   bool inferBusCounts = false) {
        auto& graph = track.graph();
        auto nodes = createEmptyArray();
        for (const auto& [id, node] : graph.nodes()) {
            if (!node) continue;
            auto entry = createObject("", "id", id, "name", node->displayName(), "bypassed", node->bypassed());
            if (auto* plugin = dynamic_cast<AudioPluginNode*>(node)) {
                entry.setMember("instance_id", plugin->instanceId());
                if (auto* instance = plugin->instance()) {
                    entry.setMember("plugin_format", instance->formatName());
                    entry.setMember("plugin_id", instance->pluginId());
                }
            }
            if (auto* buses = node->audioBuses()) {
                entry.setMember("inputs", enabledBuses(buses->audioInputBuses(), inferBusCounts ? &inputs : nullptr));
                entry.setMember("outputs", enabledBuses(buses->audioOutputBuses(), inferBusCounts ? &outputs : nullptr));
                entry.setMember("event_input", buses->hasEventInputs());
            }
            nodes.addArrayElement(std::move(entry));
        }
        auto result = createObject("", "nodes", nodes, "inputs", static_cast<int64_t>(inputs),
            "outputs", static_cast<int64_t>(outputs), "muted", track.muted(), "solo", track.solo());
        if (auto* extension = graph.getExtension<GraphConnectionExtension>()) {
            auto edges = createEmptyArray();
            for (const auto& connection : extension->connections())
                edges.addArrayElement(createObject("", "id", connection.id,
                    "event", connection.bus_type == AudioPluginGraphBusType::Event,
                    "source", endpoint(graph, connection.source), "target", endpoint(graph, connection.target)));
            result.setMember("edges", std::move(edges));
        } else if (graph.providerId().empty()) {
            auto order = createEmptyArray();
            for (auto id : track.orderedInstanceIds())
                if (auto* plugin = graph.getPluginNode(id)) order.addArrayElement(plugin->nodeId());
            // The standard linear graph appends these built-ins after the plugins.
            for (auto* id : {"builtin:track_gain", "engine-output-analyser"})
                if (graph.getNode(id)) order.addArrayElement(std::string(id));
            if (order.size() == nodes.size()) result.setMember("linear", std::move(order));
        }
        return result;
    }

    inline choc::value::Value read(uapmd::SequencerEngine& engine) {
        auto tracks = createEmptyArray();
        auto routes = createEmptyArray();
        const auto& contexts = engine.data().tracks;
        const auto& document = engine.document();
        const auto& active = engine.tracks();
        uint32_t routedMasterInputs = 0;
        for (size_t index = 0; index < active.size(); ++index) {
            auto* context = index < contexts.size() ? contexts[index] : nullptr;
            auto& current = *active[index];
            const auto trackIndex = static_cast<uapmd::uapmd_track_index_t>(index);
            const auto inputs = context ? static_cast<uint32_t>(context->audioInBusCount()) : 0;
            const auto outputs = context ? static_cast<uint32_t>(context->audioOutBusCount()) : 0;
            auto entry = track(current, inputs, outputs);
            entry.setMember("index", static_cast<int64_t>(index));
            if (const auto id = document.addresses().trackReferenceId(trackIndex)) {
                entry.setMember("id", *id);
                if (const auto info = document.view().getTrack(*id); info && !info->properties.path.empty())
                    entry.setMember("name", info->properties.path);
            }
            tracks.addArrayElement(std::move(entry));
            for (uint32_t bus = 0; bus < outputs; ++bus) {
                const auto target = engine.trackOutputBusRoutingTarget(trackIndex, bus);
                const bool master = target.type == TrackOutputRoutingTargetType::MASTER_INPUT_BUS;
                if (master)
                    routedMasterInputs = std::max(routedMasterInputs, target.bus_index + 1);
                if (target.type != TrackOutputRoutingTargetType::DISABLED)
                    routes.addArrayElement(createObject("", "track", static_cast<int64_t>(index),
                        "source", static_cast<int64_t>(bus), "target", static_cast<int64_t>(target.bus_index),
                        "master", master));
            }
        }
        auto result = createObject("", "tracks", tracks, "routes", routes);
        if (auto* device = uapmd::defaultDeviceIODispatcher()->audio())
            result.setMember("device", createObject("", "name", repl_playback_device::name(device),
                "sample_rate", device->sampleRate(), "channels", static_cast<int64_t>(device->outputChannels())));
        if (auto* master = engine.masterTrack()) {
            auto* layout = master->graph().getExtension<AudioBusesLayoutExtension>();
            const auto buses = layout ? layout->busesLayout() : AudioGraphBusesLayout{};
            // Simple Master exposes no context layout. Include the buses known
            // from its current plug-ins and from the routes into the Master.
            result.setMember("master", track(*master, std::max(buses.audio_input_bus_count, routedMasterInputs),
                buses.audio_output_bus_count, !layout));
        }
        return result;
    }
}
