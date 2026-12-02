#pragma once
#include <future>
#include <uapmd-graph/uapmd-graph.hpp>

namespace repl_project_patches {
    // Bridge the existing UAPMD serialization extension to Rust display metadata.
    struct Extension final : uapmd::ProjectSerializationExtension {
        uapmd::TimelineFacade& timeline;
        std::filesystem::path projectFile;
        std::vector<uint8_t> data;

        explicit Extension(uapmd::TimelineFacade& timeline) : timeline(timeline) {
            timeline.addProjectSerializationExtension(*this);
        }
        ~Extension() override { timeline.removeProjectSerializationExtension(*this); }

        std::string_view extensionId() const override { return "org.cat2151.cat-smf-editor.patch-references"; }

        bool loadProjectExtensionData(uapmd::ProjectSerializationReadContext& context, std::string&) override {
            projectFile = context.projectFile();
            return true;
        }

        bool saveProjectExtensionData(uapmd::ProjectSerializationWriteContext& context, std::string& error) override {
            return data.empty() || context.writeExtensionFile(extensionId(), "patches.json", data, error);
        }
    };

    inline choc::value::Value slots(uapmd::SequencerEngine& engine) {
        auto result = choc::value::createEmptyArray();
        auto add = [&](uapmd::SequencerTrack& track, int index, std::string trackId) {
            for (const auto& [id, node] : track.graph().nodes()) {
                auto* plugin = dynamic_cast<uapmd_graph::AudioPluginNode*>(node);
                if (!plugin || !plugin->instance()) continue;
                auto* instance = plugin->instance();
                result.addArrayElement(choc::value::createObject("", "track_index", index,
                    "track_id", trackId, "node_id", id, "instance_id", plugin->instanceId(),
                    "format", instance->formatName(), "plugin_id", instance->pluginId()));
            }
        };
        const auto& addresses = engine.document().addresses();
        const auto& tracks = engine.tracks();
        for (size_t index = 0; index < tracks.size(); ++index) {
            if (tracks[index])
                add(*tracks[index], static_cast<int>(index), addresses.trackReferenceId(static_cast<int>(index)).value_or(""));
        }
        if (auto* master = engine.masterTrack())
            add(*master, -1, addresses.trackReferenceId(uapmd::kMasterTrackIndex).value_or("master_track"));
        return result;
    }
}

// Desktop-only path binding to UAPMD's archive save (project.save writes a
// directory project even when given a .uapmdz filename), and resolved-path load.
static const char* project_api(const char* request, bool open, const char* (*rust)(const char*)) {
    static thread_local std::string result;
    try {
        const auto args = choc::json::parse(request);
        const auto api = args["api"].get<std::string>();
        if (api != "project.saveArchive" && api != "project.load") return nullptr;
        if (!open) throw std::runtime_error("No session");
        const auto path = args["filepath"].get<std::string>();
        if (path.empty()) throw std::runtime_error("Project path is empty");
        auto promise = std::make_shared<std::promise<uapmd_app::AppModel::ProjectResult>>();
        auto future = promise->get_future();
        auto& model = uapmd_app::AppModel::instance();
        auto& engine = *model.sequencer().engine();
        repl_project_patches::Extension extension(engine.timeline());
        const auto metadata = [&](const std::string& mode, const std::string& file) {
            if (!rust) return choc::value::Value{};
            auto input = choc::value::createObject("", "api", mode, "filepath", file,
                "slots", repl_project_patches::slots(engine));
            if (args.hasObjectMember("patches")) input.setMember("patches", args["patches"]);
            const auto reply = choc::json::parse(rust(choc::json::toString(input).c_str()));
            if (!reply["ok"].getWithDefault<bool>(false))
                throw std::runtime_error(reply["error"].get<std::string>());
            return choc::value::Value(reply["value"]);
        };
        if (api == "project.load") {
            model.loadProjectFromResolvedPath(std::filesystem::u8path(path),
                [promise](uapmd_app::AppModel::ProjectResult loaded) {
                    promise->set_value(std::move(loaded));
                });
        } else {
            const auto data = metadata("project.patchReferences.save", path);
            if (!data.isVoid()) {
                const auto json = choc::json::toString(data);
                extension.data.assign(json.begin(), json.end());
            }
            // Desktop document handles identify filesystem paths. No picker is
            // needed for this explicit script destination, which may not exist yet.
            model.saveProjectToDocument({path, {}, {}},
                [promise](uapmd::DocumentIOResult saved) {
                    promise->set_value({saved.success, std::move(saved.error)});
                });
        }
        // Plugin state capture/restore posts completions to this control thread.
        while (future.wait_for(std::chrono::milliseconds(0)) != std::future_status::ready) {
            remidy::EventLoop::processQueuedTasks();
            std::this_thread::sleep_for(std::chrono::milliseconds(2));
        }
        const auto completed = future.get();
        if (!completed.success) throw std::runtime_error(completed.error);
        auto reply = choc::value::createObject("", "ok", true, "value", path);
        if (api == "project.load") {
            auto file = extension.projectFile.u8string();
            const auto patches = metadata("project.patchReferences.load", std::string(file.begin(), file.end()));
            reply.setMember("value", choc::value::createObject("", "path", path, "patches", patches));
        }
        result = choc::json::toString(reply);
    } catch (const std::exception& error) {
        result = choc::json::toString(choc::value::createObject("", "ok", false, "error", error.what()));
    }
    return result.c_str();
}
