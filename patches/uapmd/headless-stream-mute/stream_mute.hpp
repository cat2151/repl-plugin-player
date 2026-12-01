#pragma once

#include <audioclient.h>
#include <atomic>

namespace repl_stream_mute {
inline std::atomic<bool> enabled{false};

// GetService and Release both run on the WASAPI command thread.
inline HRESULT mute(IAudioClient* client) {
    IAudioStreamVolume* volume = nullptr;
    HRESULT result = client->GetService(__uuidof(IAudioStreamVolume), reinterpret_cast<void**>(&volume));
    if (FAILED(result))
        return result;

    UINT32 channels = 0;
    result = volume->GetChannelCount(&channels);
    if (SUCCEEDED(result)) {
        float levels[32]{}; // WASAPI's WAVEFORMATEXTENSIBLE channel mask has 32 positions.
        result = channels > 0 && channels <= 32 ? volume->SetAllVolumes(channels, levels) : E_UNEXPECTED;
    }
    volume->Release();
    return result;
}
}

extern "C" __declspec(dllexport) void repl_silence_playback() {
    repl_stream_mute::enabled.store(true);
}
