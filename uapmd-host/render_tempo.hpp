#pragma once
#include <algorithm>
#include <optional>

// A MIDI file put on any track adds its tempos to the master track, so the one on a render's
// track would move the measures and stretch the clips of every other track. Between hold and
// release the tempo map is read as it was at hold, and keepOthers times the other tracks by it.
namespace repl_render_tempo {

struct Held {
    uapmd::TimelineFacade::MasterTrackSnapshot points;
    uapmd::TempoMap map;
};
inline std::optional<Held> held;

inline void hold(uapmd::SequencerEngine& engine) {
    held = Held{engine.timeline().buildMasterTrackSnapshot(), engine.timeline().masterTempoMap()};
}
inline void release() { held.reset(); }

inline uapmd::TimelineFacade::MasterTrackSnapshot points(uapmd::SequencerEngine& engine) {
    return held ? held->points : engine.timeline().buildMasterTrackSnapshot();
}

// As UAPMD's MidiClipReader::applyMasterTempoMapToMusicalClips does with the master track's
// map: a clip that ran to the end of its content still does, a resized one keeps its length.
inline void keepOthers(uapmd::SequencerEngine& engine, int32_t renderTrack) {
    if (!held) return;
    const double rate = std::max(1.0, static_cast<double>(engine.currentSampleRate()));
    const auto tracks = engine.timeline().tracks();
    for (size_t index = 0; index < tracks.size(); ++index) {
        if (static_cast<int32_t>(index) == renderTrack || !tracks[index]) continue;
        auto& track = *tracks[index];
        for (const auto& clip : track.clipManager().getAllClips()) {
            const auto node = track.getSourceNode(clip.sourceNodeInstanceId);
            auto* midi = dynamic_cast<uapmd::MidiClipSourceNode*>(node.get());
            if (!midi) continue;
            const bool toEnd = clip.sourceOffsetSamples + clip.durationSamples == midi->totalLength();
            if (held->points.tempoPoints.empty()) midi->clearPlaybackTempoMap();
            else midi->setTimelineTempoMap(held->map,
                static_cast<double>(clip.position.samples - clip.sourceOffsetSamples) / rate);
            if (toEnd)
                track.clipManager().resizeClip(clip.clipId,
                    std::max<int64_t>(1, midi->totalLength() - clip.sourceOffsetSamples));
        }
    }
}

} // namespace repl_render_tempo
