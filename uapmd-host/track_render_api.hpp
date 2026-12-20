#pragma once

#include "../patches/uapmd/render-skip-restore/skip_restore.hpp"
#include "render_tempo.hpp"

// UAPMD's existing-instance track render (the one freezing uses), driven by the
// control script: begin, then step until complete, then finish. Begin refuses
// while the transport plays, and the realtime callback is silent until finish.
// The finished render stays here for `repl_track_render_channel` until the next begin.
namespace repl_track_render {

class Sink final : public uapmd::OfflineTrackRenderSink {
public:
    std::vector<std::vector<float>> channels;
    bool writeFrames(const float* const* data, uint32_t channelCount, uint32_t frames, std::string&) override {
        if (channels.size() != channelCount) channels.resize(channelCount);
        for (uint32_t c = 0; c < channelCount; ++c)
            channels[c].insert(channels[c].end(), data[c], data[c] + frames);
        return true;
    }
};

inline std::unique_ptr<Sink> sink;
inline std::unique_ptr<Sink> finished;
inline int32_t sample_rate{};

inline choc::value::Value begin(uapmd::SequencerEngine& engine, const choc::value::Value& args) {
    const auto track = engine.document().view().getTrack(args["trackId"].get<std::string>());
    if (!track || track->trackIndex < 0) throw std::runtime_error("Invalid render track");
    repl_render_tempo::keepOthers(engine, track->trackIndex);
    auto next = std::make_unique<Sink>();
    uapmd::OfflineTrackRenderSettings settings;
    settings.trackIndex = track->trackIndex;
    settings.startSample = args["startSample"].get<int64_t>();
    settings.endSample = args["endSample"].get<int64_t>();
    settings.sampleRate = engine.currentSampleRate();
    settings.include_plugin_tail = args["tail"].getWithDefault<bool>(false);
    settings.sink = next.get();
    std::string error;
    if (!engine.beginOfflineTrackRender(settings, error)) throw std::runtime_error(error);
    sink = std::move(next);
    finished.reset();
    sample_rate = settings.sampleRate;
    return {};
}

inline choc::value::Value step(uapmd::SequencerEngine& engine) {
    const auto step = engine.renderOfflineTrackStep(std::numeric_limits<uint32_t>::max());
    const char* state = step.state == uapmd::OfflineTrackRenderStepState::Complete ? "complete"
        : step.state == uapmd::OfflineTrackRenderStepState::InProgress ? "progress" : "error";
    return choc::value::createObject("", "state", state, "progress", step.progress.progress,
        "error", step.errorMessage);
}

// The plugins keep the state the render left: every caller either takes the render track
// back or begins again, which saves their state anew.
inline choc::value::Value finish(uapmd::SequencerEngine& engine, const choc::value::Value& args) {
    const bool canceled = args["canceled"].getWithDefault<bool>(false);
    const auto result = [&] {
        repl_render_skip_restore::Scope skip;
        return engine.finishOfflineTrackRender(canceled);
    }();
    auto rendered = std::move(sink);
    // A cancelled render reports itself as failed with this message alone; other errors
    // (restoring the plugins) still count.
    if (!result.success && !(canceled && result.errorMessage == "Track render canceled."))
        throw std::runtime_error(result.errorMessage.empty() ? "Track render failed" : result.errorMessage);
    const auto channels = static_cast<int32_t>(rendered ? rendered->channels.size() : 0);
    if (!canceled) finished = std::move(rendered);
    return choc::value::createObject("", "frames", result.renderedFrames, "channels", channels, "sampleRate", sample_rate);
}

} // namespace repl_track_render

// Channel `channel` of the last finished render, or of the frames rendered so far while a
// render runs, or null past its channels; `channels`, `frames` and `rate` describe that
// render (zero channels when there is none).
extern "C" __declspec(dllexport) const float* repl_track_render_channel(
    uint32_t channel, uint32_t* channels, uint64_t* frames, int32_t* rate) {
    const auto& finished = repl_track_render::finished ? repl_track_render::finished : repl_track_render::sink;
    *channels = finished ? static_cast<uint32_t>(finished->channels.size()) : 0;
    *frames = *channels ? finished->channels[0].size() : 0;
    *rate = repl_track_render::sample_rate;
    return channel < *channels ? finished->channels[channel].data() : nullptr;
}

static const char* track_render_api(const std::string& api, const char* request, bool sessionOpen) {
    if (api != "render.begin" && api != "render.step" && api != "render.finish" &&
        api != "render.holdTempo" && api != "render.releaseTempo") return nullptr;
    static thread_local std::string result;
    try {
        if (!sessionOpen) throw std::runtime_error("No session");
        const auto args = choc::json::parse(request);
        auto& engine = *uapmd_app::AppModel::instance().sequencer().engine();
        if (api == "render.holdTempo") repl_render_tempo::hold(engine);
        else if (api == "render.releaseTempo") repl_render_tempo::release();
        const auto value = api == "render.holdTempo" || api == "render.releaseTempo" ? choc::value::Value()
            : api == "render.begin" ? repl_track_render::begin(engine, args)
            : api == "render.step" ? repl_track_render::step(engine) : repl_track_render::finish(engine, args);
        result = choc::json::toString(choc::value::createObject("", "ok", true, "value", value));
    } catch (const std::exception& error) {
        result = choc::json::toString(choc::value::createObject("", "ok", false, "error", error.what()));
    }
    return result.c_str();
}
