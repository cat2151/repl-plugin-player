#pragma once
#include <unordered_map>
#include <unordered_set>
#include "render_tempo.hpp"

// Private display metadata, not a second project or playback model.
struct TimelineView {
    // The tempo map and each MIDI clip's events; only the clips in `only` when it is given.
    static choc::value::Value read(uapmd::SequencerEngine& engine,
                                   const std::unordered_set<std::string>* only = nullptr) {
        auto tracks = choc::value::createEmptyArray();
        for (const auto* track : engine.timeline().tracks()) {
            const auto& id = track->referenceId();
            auto clips = choc::value::createEmptyArray();
            // Scripts name clips by document id; the projection pairs them by it.
            std::unordered_map<int32_t, std::string> clipIds;
            const auto& document = engine.document().view();
            for (const auto& clipId : document.clipIds(id))
                if (const auto snapshot = document.getClip(clipId)) clipIds[snapshot->clipNumericId] = snapshot->clipId;
            const auto allClips = track->clipManager().getAllClips();
            for (const auto& clip : allClips) {
                if (clip.clipType != uapmd::ClipType::Midi) continue;
                if (only && !only->contains(clipIds[clip.clipId])) continue;
                auto node = const_cast<uapmd::TimelineTrack*>(track)->getSourceNode(clip.sourceNodeInstanceId);
                auto* midi = dynamic_cast<uapmd::MidiClipSourceNode*>(node.get());
                if (!midi) continue;
                const auto& words = midi->umpEvents();
                const auto& samples = midi->eventTimestampsSamples();
                auto events = choc::value::createEmptyArray();
                for (size_t i = 0; i < words.size() && i < samples.size();) {
                    const auto count = static_cast<size_t>(umppi::umpSizeInInts(words[i] >> 28));
                    if (!count || count > words.size() - i) break;
                    auto message = choc::value::createEmptyArray();
                    for (size_t j = 0; j < count; ++j) message.addArrayElement(static_cast<int64_t>(words[i + j]));
                    events.addArrayElement(choc::value::createObject("", "sample", static_cast<int64_t>(samples[i]), "words", message));
                    i += count;
                }
                clips.addArrayElement(choc::value::createObject("", "clipId", clipIds[clip.clipId], "events", events));
            }
            tracks.addArrayElement(choc::value::createObject("", "trackId", id, "clips", clips));
        }
        auto value = tempoMap(engine);
        value.setMember("tracks", tracks);
        return value;
    }

    // The master tempo and time signature points, without building any clip's events; while
    // a render runs, those from before it.
    static choc::value::Value tempoMap(uapmd::SequencerEngine& engine) {
        const auto metadata = repl_render_tempo::points(engine);
        auto tempos = choc::value::createEmptyArray();
        for (const auto& point : metadata.tempoPoints)
            tempos.addArrayElement(choc::value::createObject("", "seconds", point.timeSeconds, "bpm", point.bpm));
        auto signatures = choc::value::createEmptyArray();
        for (const auto& point : metadata.timeSignaturePoints)
            signatures.addArrayElement(choc::value::createObject("", "seconds", point.timeSeconds,
                "numerator", static_cast<int32_t>(point.signature.numerator),
                "denominator", static_cast<int32_t>(point.signature.denominator)));
        return choc::value::createObject("", "tempos", tempos, "signatures", signatures);
    }
};
