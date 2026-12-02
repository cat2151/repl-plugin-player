#pragma once
#include <array>
#include "../patches/uapmd/signal-activity/observer.hpp"

using GraphActivityAudio = bool (*)(const void*, const char*, uint32_t, uint32_t,
    const void* const*, size_t, size_t, uint32_t);
using GraphActivityEvents = void (*)(const void*, uint32_t, int64_t, const uint32_t*,
    size_t, size_t, uint32_t);

inline void observeSignalAudio(GraphActivityAudio callback, const void* capture, const char* node,
                               uint32_t source, uapmd::AudioProcessContext& context) noexcept {
    const auto frames = context.frameCount();
    if (frames <= 0) return;
    const bool input = source == repl_signal_activity::input;
    const auto buses = input ? context.audioInBusCount() : context.audioOutBusCount();
    const bool wide = context.masterContext().audioDataType() == remidy::AudioContentType::Float64;
    for (int32_t bus = 0; bus < buses; ++bus) {
        const auto capacity = input ? context.inputBusBufferCapacityInFrames(bus)
                                    : context.outputBusBufferCapacityInFrames(bus);
        const auto samples = std::min(static_cast<size_t>(frames), capacity);
        const auto channels = input ? context.inputChannelCount(bus) : context.outputChannelCount(bus);
        // Ask which buses have wires before collecting any channel pointers.
        if (samples == 0 || channels <= 0 || !callback(capture, node, source, bus, nullptr, 0, 0, 0)) continue;
        std::array<const void*, 32> buffers;
        for (int32_t start = 0; start < channels;) {
            const auto count = std::min<size_t>(buffers.size(), channels - start);
            for (size_t i = 0; i < count; ++i) {
                const auto ch = static_cast<uint32_t>(start + i);
                if (input)
                    buffers[i] = wide ? static_cast<const void*>(context.getDoubleInBuffer(bus, ch))
                                      : context.getFloatInBuffer(bus, ch);
                else
                    buffers[i] = wide ? static_cast<const void*>(context.getDoubleOutBuffer(bus, ch))
                                      : context.getFloatOutBuffer(bus, ch);
            }
            callback(capture, node, source, bus, buffers.data(), count, samples, wide);
            start += static_cast<int32_t>(count);
        }
    }
}
