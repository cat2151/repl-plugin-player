#pragma once
#include <mutex>
#include <set>

// The MIDI clips whose content changed since the last take, so the timeline reader
// re-reads only them. `full` asks for every clip: a load, a close, a clip event without
// an id, or an event that recommends a full resync.
class TimelineChanges final : public uapmd::ProjectDocumentEventListener {
    std::mutex mutex;
    std::set<std::string> clips;
    bool full{};
    uapmd::ProjectDocumentEventSource* source{};
    uapmd::ProjectDocumentEventListenerToken token{};

    void note(const uapmd::ProjectDocumentEvent& event, bool clip = false, bool whole = false) {
        std::lock_guard lock(mutex);
        if (whole || event.fullResyncRecommended() || (clip && !event.clipId())) full = true;
        else if (clip) clips.insert(*event.clipId());
    }

public:
    void attach(uapmd::ProjectDocumentEventSource& events) {
        source = &events;
        token = events.addProjectDocumentEventListener(*this);
    }
    void detach() {
        if (source) source->removeProjectDocumentEventListener(token);
        source = nullptr;
    }
    // `{full, clips}` since the last take, and forgets them.
    choc::value::Value take() {
        std::lock_guard lock(mutex);
        auto ids = choc::value::createEmptyArray();
        for (const auto& id : clips) ids.addArrayElement(id);
        auto value = choc::value::createObject("", "full", full, "clips", ids);
        clips.clear();
        full = false;
        return value;
    }

    void projectLoaded(const uapmd::ProjectDocumentEvent& e) override { note(e, false, true); }
    void projectClosing(const uapmd::ProjectDocumentEvent& e) override { note(e, false, true); }
    void projectSaved(const uapmd::ProjectDocumentEvent& e) override { note(e); }
    void masterTrackChanged(const uapmd::ProjectDocumentEvent& e) override { note(e); }
    void trackAdded(const uapmd::ProjectDocumentEvent& e) override { note(e); }
    void trackRemoved(const uapmd::ProjectDocumentEvent& e) override { note(e); }
    void trackChanged(const uapmd::ProjectDocumentEvent& e) override { note(e); }
    void clipAdded(const uapmd::ProjectDocumentEvent& e) override { note(e, true); }
    void clipRemoved(const uapmd::ProjectDocumentEvent& e) override { note(e, true); }
    void clipChanged(const uapmd::ProjectDocumentEvent& e) override { note(e, true); }
    void audioSourceAdded(const uapmd::ProjectDocumentEvent& e) override { note(e); }
    void audioSourceRemoved(const uapmd::ProjectDocumentEvent& e) override { note(e); }
    void audioSourceChanged(const uapmd::ProjectDocumentEvent& e) override { note(e); }
    void pluginGraphChanged(const uapmd::ProjectDocumentEvent& e) override { note(e); }
};
