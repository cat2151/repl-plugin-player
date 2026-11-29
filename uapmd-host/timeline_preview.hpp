#pragma once
#include "timeline_preview_track.hpp"

static void update_preview_midi(uapmd::SequencerEngine& engine, const choc::value::Value& args) {
    const auto& view = engine.document().view();
    const auto track = view.getTrack(args["trackId"].get<std::string>());
    if (!track || track->trackIndex < 0)
        throw std::runtime_error("Invalid preview track");
    auto& timeline = engine.timeline();
    const auto index = track->trackIndex;
    const auto updates = args["clips"];
    if (!updates.isArray())
        throw std::runtime_error("Expected a list of MIDI clips");

    std::vector<uapmd::ProjectClipFragment> changed;
    for (uint32_t i = 0; i < updates.size(); ++i) {
        const auto update = updates[i];
        const auto clip = view.getClip(update["clipId"].get<std::string>());
        if (!clip || clip->trackIndex != index)
            throw std::runtime_error("Invalid preview clip");
        auto fragment = timeline.captureClipFragment(index, clip->clipNumericId);
        const auto words = update["events"];
        if (!fragment || !fragment->isMidi() || !words.isArray() || words.size() != fragment->umpEvents.size())
            throw std::runtime_error("MIDI update must keep the size of the original event stream");
        bool differs = false;
        for (uint32_t wordIndex = 0; wordIndex < words.size(); ++wordIndex) {
            const auto word = words[wordIndex].get<int64_t>();
            if (word < 0 || word > UINT32_MAX)
                throw std::runtime_error("Invalid UMP word");
            auto& previous = fragment->umpEvents[wordIndex];
            differs |= previous != static_cast<uint32_t>(word);
            previous = static_cast<uint32_t>(word);
        }
        if (differs) changed.push_back(std::move(*fragment));
    }
    if (changed.empty()) return;

    constexpr auto internal = uapmd::ProjectMutationOrigin::Internal;
    // Publish the new streams together, clear queued old events and release
    // held voices, leaving the transport at its current position.
    engine.resetTrackProcessingState(index, false, [&] {
        for (auto& fragment : changed) {
            const auto numericId = fragment.clip.clipId;
            if (!timeline.replaceMidiClipContent(index, numericId, std::move(fragment.umpEvents),
                    std::move(fragment.umpTickTimestamps), internal))
                throw std::runtime_error("Could not update MIDI preview");
            engine.commands().resizeClip(index, numericId, fragment.clip.durationSamples, internal);
        }
        if (engine.isPlaybackActive())
            for (const auto& [id, node] : engine.tracks()[index]->graph().plugins())
                node->requestStopFlush();
    });
}

// Bridge the document's bulk MIDI and mixer operations to the control script.
static choc::value::Value timeline_preview_operation(
    uapmd::SequencerEngine& engine, const std::string& api, const choc::value::Value& args) {
    auto& timeline = engine.timeline();
    const auto& view = engine.document().view();
    constexpr auto internal = uapmd::ProjectMutationOrigin::Internal;
    if (api == "timeline.updatePreviewMidi") {
        update_preview_midi(engine, args);
        return {};
    }
    if (api == "timeline.copyPreviewTrack" || api == "timeline.removePreviewTrack"
        || api == "timeline.commitPreviewTrack") {
        const auto track = view.getTrack(args["trackId"].get<std::string>());
        if (!track && api == "timeline.removePreviewTrack") return {};
        if (!track || track->trackIndex < 0) throw std::runtime_error("Invalid preview track");
        if (api == "timeline.copyPreviewTrack") return copy_preview_track(engine, track->trackIndex);
        if (api == "timeline.commitPreviewTrack") commit_preview_track(engine, track->trackIndex);
        else if (!engine.removeTrack(track->trackIndex))
            throw std::runtime_error("Could not remove preview track");
        return {};
    }
    if (api == "timeline.trackMix") {
        const auto track = view.getTrack(args["trackId"].get<std::string>());
        if (!track || track->trackIndex < 0)
            throw std::runtime_error("Invalid mixer track");
        const auto index = track->trackIndex;
        const auto& mixer = *engine.tracks().at(index);
        auto& commands = engine.commands();
        if (args["solo"].isBool() && mixer.solo() != args["solo"].get<bool>())
            commands.setTrackSolo(index, args["solo"].get<bool>(), internal);
        if (args["muted"].isBool() && mixer.muted() != args["muted"].get<bool>())
            commands.setTrackMuted(index, args["muted"].get<bool>(), internal);
        if (args["gain"].isFloat() || args["gain"].isInt()) {
            const auto gain = args["gain"].get<double>();
            if (!std::isfinite(gain) || gain < 0
                || (mixer.trackGain() != gain && !commands.setTrackGain(index, gain, internal)))
                throw std::runtime_error("Could not set preview gain");
        }
        return choc::value::createObject("", "solo", mixer.solo(), "muted", mixer.muted(),
            "gain", mixer.trackGain());
    }

    const auto clipId = args["clipId"].get<std::string>();
    const auto clip = view.getClip(clipId);
    if (!clip || clip->trackIndex < 0) {
        if (api == "timeline.removePreviewClip") return {};
        throw std::runtime_error("Invalid MIDI clip");
    }
    const auto index = clip->trackIndex;
    const auto numericId = clip->clipNumericId;
    if (api == "timeline.removePreviewClip") {
        if (!timeline.removeClipFromTrack(index, numericId, internal))
            throw std::runtime_error("Could not remove preview clip");
        return {};
    }
    auto fragment = timeline.captureClipFragment(index, numericId);
    if (!fragment || !fragment->isMidi())
        throw std::runtime_error("Could not read MIDI clip");
    if (api == "timeline.commitMidiCopy") {
        const auto added = timeline.pasteClipFragment(index, *fragment);
        if (!added.success) throw std::runtime_error(added.error);
        return {};
    }
    const auto target = view.getTrack(args["trackId"].get<std::string>());
    if (!target || target->trackIndex < 0 || target->trackIndex == index)
        throw std::runtime_error("Invalid preview destination");
    // The copy owns its MIDI content and stays at the source's current timeline
    // position. It does not carry references to the input clip or external file.
    fragment->clip.setTimeReference(uapmd::TimeReference::fromContainerStart(
        {}, fragment->clip.position.toSeconds(engine.currentSampleRate())), engine.currentSampleRate());
    fragment->clip.filepath.clear();
    fragment->clip.needsFileSave = true;
    fragment->extensionState.clear();
    const auto added = timeline.attachClipFragment(target->trackIndex, *fragment,
        uapmd::ProjectObjectIdPolicy::Mint);
    if (!added.success) throw std::runtime_error(added.error);
    const auto* copy = timeline.tracks().at(target->trackIndex)->clipManager().getClip(added.clipId);
    return choc::value::createString(copy->referenceId);
}
