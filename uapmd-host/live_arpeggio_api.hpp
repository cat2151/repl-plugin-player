#pragma once
#include "live_sequence_api.hpp"
#include "render_tempo.hpp"
#include <atomic>
#include <cmath>
#include <cstdint>
#include <limits>
#include <stdexcept>
#include <vector>

// Layout mirrors extension-api/src/arpeggio.rs; the loader verifies the sizes.
namespace repl_arpeggio {
struct Note { uint32_t tick{}, length{}; uint8_t pitch{}, velocity{}; };
struct Phrase { const Note* notes{}; uint32_t count{}, loop_ticks{}; double bpm{}; };
struct TempoPoint { double seconds{}, bpm{}; };
struct Place { int64_t sample{}; double tick{}; };
struct Block {
    int32_t track{};
    uint32_t frames{};
    double rate{};
    bool playing{};
    uint8_t group{};
    uint32_t preroll{};
    int64_t sample{}, loop_start{}, loop_end{};
    uint32_t* words{};
    size_t used{}, capacity{};
};
struct Api {
    uint32_t version;
    size_t note_size, phrase_size, tempo_size, block_size, place_size;
    void* (*create)();
    void (*destroy)(void*);
    const char* (*set)(void*, int32_t, const Phrase*);
    void (*set_song)(void*, const TempoPoint*, uint32_t);
    void (*clear)(void*);
    int32_t (*track)(void*);
    void (*tracks_changed)(void*, int32_t, bool);
    void (*render)(void*, Block*);
    bool (*place)(void*, Place*);
};
inline const Api* api{};
}

extern "C" __declspec(dllexport) bool repl_set_arpeggio_api(const repl_arpeggio::Api* value) {
    if (!value || value->version != 3 || value->note_size != sizeof(repl_arpeggio::Note) ||
        value->phrase_size != sizeof(repl_arpeggio::Phrase) ||
        value->tempo_size != sizeof(repl_arpeggio::TempoPoint) || value->block_size != sizeof(repl_arpeggio::Block) ||
        value->place_size != sizeof(repl_arpeggio::Place))
        return false;
    repl_arpeggio::api = value;
    return true;
}

// UAPMD adapter only; the clock and the merge with the track's events live in Rust evolve.dll.
class LiveArpeggio final : public uapmd::AudioProcessingEventHandler,
                           public uapmd::SequencerProcessingLifecycleListener,
                           public uapmd::ProjectDocumentEventListener {
    uapmd::SequencerEngine& engine;
    void* handle;
    std::atomic<int32_t> instrument{-1};
    uapmd::ProjectDocumentEventListenerToken token{};

    template<class T> static T whole(const choc::value::ValueView& value) {
        const auto number = value.get<double>();
        if (!(number >= 0 && number <= std::numeric_limits<T>::max()) || number != std::floor(number))
            throw std::runtime_error("Invalid number in the arpeggio");
        return static_cast<T>(number);
    }
    void findInstrument() {
        const auto track = repl_arpeggio::api->track(handle);
        const auto& tracks = engine.tracks();
        instrument = track < 0 || static_cast<size_t>(track) >= tracks.size() ? -1 : event_instrument(*tracks[track]);
    }
    void readSong() {
        std::vector<repl_arpeggio::TempoPoint> points;
        for (const auto& point : repl_render_tempo::points(engine).tempoPoints)
            points.push_back({point.timeSeconds, point.bpm});
        repl_arpeggio::api->set_song(handle, points.data(), static_cast<uint32_t>(points.size()));
    }
    // Only a search of wrapToLoopRT tells the audio thread where the loop is.
    void findLoop(repl_arpeggio::Block& block) const {
        const auto& timeline = engine.timeline();
        const auto wraps = [&](int64_t sample) { return timeline.wrapToLoopRT(sample) != sample; };
        auto before = block.sample, end = block.sample + block.frames;
        if (!wraps(end)) return;
        while (end - before > 1) {
            const auto middle = before + (end - before) / 2;
            (wraps(middle) ? end : before) = middle;
        }
        block.loop_start = timeline.wrapToLoopRT(end);
        block.loop_end = end;
    }
public:
    explicit LiveArpeggio(uapmd::SequencerEngine& value)
        : engine(value), handle(repl_arpeggio::api ? repl_arpeggio::api->create() : nullptr) {
        if (!handle) throw std::runtime_error("Rust arpeggio API is not connected");
        engine.addAudioProcessingEventHandler(*this);
        engine.addProcessingLifecycleListener(*this);
        token = engine.timeline().projectDocumentEvents().addProjectDocumentEventListener(*this);
    }
    ~LiveArpeggio() {
        engine.timeline().projectDocumentEvents().removeProjectDocumentEventListener(token);
        engine.removeAudioProcessingEventHandler(*this);
        engine.removeProcessingLifecycleListener(*this);
        repl_arpeggio::api->destroy(handle);
    }
    LiveArpeggio(const LiveArpeggio&) = delete;
    LiveArpeggio& operator=(const LiveArpeggio&) = delete;
    void set(const choc::value::ValueView& args) {
        const auto track = whole<int32_t>(args["track"]);
        if (static_cast<size_t>(track) >= engine.tracks().size()) throw std::runtime_error("Invalid track index");
        const auto list = args["notes"];
        if (!list.isArray()) throw std::runtime_error("Expected arpeggio notes");
        std::vector<repl_arpeggio::Note> notes;
        notes.reserve(list.size());
        for (const auto& note : list)
            notes.push_back({whole<uint32_t>(note["tick"]), whole<uint32_t>(note["length"]),
                             whole<uint8_t>(note["pitch"]), whole<uint8_t>(note["velocity"])});
        const repl_arpeggio::Phrase phrase{notes.data(), static_cast<uint32_t>(notes.size()),
                                           whole<uint32_t>(args["loopTicks"]), args["bpm"].get<double>()};
        readSong();
        if (const auto* error = repl_arpeggio::api->set(handle, track, &phrase))
            throw std::runtime_error(std::string("Invalid arpeggio: ") + error);
        findInstrument();
    }
    void clear() { repl_arpeggio::api->clear(handle); }
    // {sample, tick} where the last block that played ended, or null before one did.
    choc::value::Value place() const {
        repl_arpeggio::Place place;
        if (!repl_arpeggio::api->place(handle, &place)) return {};
        return choc::value::createObject("", "sample", static_cast<double>(place.sample), "tick", place.tick);
    }
    void masterTrackChanged(const uapmd::ProjectDocumentEvent&) override { readSong(); }
    // Each of these is called with the audio callback excluded.
    void trackAdded(int32_t index) override { repl_arpeggio::api->tracks_changed(handle, index, true); }
    void trackRemoved(int32_t index) override { repl_arpeggio::api->tracks_changed(handle, index, false); }
    void pluginGraphChanged() override { findInstrument(); }
    bool supportsParallelTrackProcessing() const noexcept override { return true; }
    void beforeTrackProcess(const uapmd::TrackAudioProcessingEvent& event) noexcept override {
        if (event.frame_count <= 0) return;
        auto& input = event.context.eventIn();
        const auto id = instrument.load();
        const auto group = id < 0 ? uint8_t{0xFF} : event.track.processingGroup(id);
        const auto& master = event.context.masterContext();
        // The clips of a track whose plugins have latency are read ahead by it.
        const auto sample = master.playbackPositionSamples() + static_cast<int64_t>(
            engine.timeline().trackRenderOffsetInSamples(event.track_index));
        repl_arpeggio::Block block{event.track_index, static_cast<uint32_t>(event.frame_count),
            static_cast<double>(master.sampleRate()), engine.isPlaybackActive(),
            group <= 15 ? group : uint8_t{0},
            static_cast<uint32_t>(std::clamp<int64_t>(engine.playbackPosition() - sample, 0, event.frame_count)),
            engine.timeline().wrapToLoopRT(sample), 0, 0, static_cast<uint32_t*>(input.getMessages()),
            input.position() / sizeof(uint32_t), input.maxMessagesInBytes() / sizeof(uint32_t)};
        findLoop(block);
        repl_arpeggio::api->render(handle, &block);
        input.position(block.used * sizeof(uint32_t));
    }
};
