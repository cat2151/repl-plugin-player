#pragma once
#include <string>

namespace uapmd { class AudioIODevice; }

namespace repl_playback_device {
    // Control thread only. Empty when the device or its name is unavailable.
    std::string name(uapmd::AudioIODevice* device);
}
