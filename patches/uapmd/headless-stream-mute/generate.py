"""Use the WASAPI command thread to mute every new playback stream."""
from pathlib import Path
import sys

IMPLEMENTATION = '#define MINIAUDIO_IMPLEMENTATION 1\n'
OPEN_PLAYBACK = '    const bool enableInput = false;\n'
RENDER_SERVICE = (
    '                    *cmd.data.createAudioClient.pResult = ma_result_from_HRESULT('
    'ma_IAudioClient_GetService((ma_IAudioClient*)cmd.data.createAudioClient.pAudioClient, '
    '&MA_IID_IAudioRenderClient, cmd.data.createAudioClient.ppAudioClientService));\n'
)
SERVICE_SETUP = (
    '        result = ma_device_create_IAudioClient_service__wasapi(pContext, deviceType, '
    '(ma_IAudioClient*)pData->pAudioClient, (void**)&pData->pRenderClient);\n'
)
REROUTE = '    result = ma_device_init_internal__wasapi(pDevice->pContext, deviceType, NULL, &data);\n'
INITIAL_OPEN = (
    '        result = ma_device_init_internal__wasapi(pDevice->pContext, ma_device_type_playback, '
    'pDescriptorPlayback->pDeviceID, &data);\n'
)


def require_once(source, anchor):
    count = source.count(anchor)
    if count != 1:
        raise ValueError(f"expected one occurrence of {anchor.strip()!r}, got {count}")


def patch_device(source):
    require_once(source, IMPLEMENTATION)
    require_once(source, OPEN_PLAYBACK)
    return source.replace(IMPLEMENTATION, (
        '#include "stream_mute.hpp"\n'
        '#define MINIAUDIO_IMPLEMENTATION 1\n'
        '#include "miniaudio_wasapi.hpp"\n'
        '#undef MINIAUDIO_IMPLEMENTATION\n'
    )).replace(OPEN_PLAYBACK, OPEN_PLAYBACK + (
        '    if (repl_stream_mute::enabled.load() && context.backend != ma_backend_wasapi) {\n'
        '        remidy_logger->logError("Headless stream mute requires WASAPI");\n'
        '        return nullptr;\n'
        '    }\n'
    ))


def patch_miniaudio(source):
    for anchor in (RENDER_SERVICE, SERVICE_SETUP, INITIAL_OPEN, REROUTE):
        require_once(source, anchor)
    return source.replace(RENDER_SERVICE, (
        '                    if (repl_stream_mute::enabled.load()) {\n'
        '                        HRESULT hr = repl_stream_mute::mute(\n'
        '                            static_cast<IAudioClient*>(cmd.data.createAudioClient.pAudioClient));\n'
        '                        if (FAILED(hr)) {\n'
        '                            ma_log_postf(ma_context_get_log(pContext), MA_LOG_LEVEL_ERROR,\n'
        '                                         "[WASAPI] Headless stream mute failed: 0x%08lx", hr);\n'
        '                            *cmd.data.createAudioClient.pResult = ma_result_from_HRESULT(hr);\n'
        '                            break;\n'
        '                        }\n'
        '                    }\n'
    ) + RENDER_SERVICE)


def main():
    device, miniaudio, output = map(Path, sys.argv[1:4])
    revision = sys.argv[4]
    for source, transform, filename in (
        (device, patch_device, "MiniAudioIODevice.cpp"),
        (miniaudio, patch_miniaudio, "miniaudio_wasapi.hpp"),
    ):
        try:
            patched = transform(source.read_text(encoding="utf-8"))
            destination = output / filename
            output.mkdir(parents=True, exist_ok=True)
            if not destination.exists() or destination.read_text(encoding="utf-8") != patched:
                destination.write_text(patched, encoding="utf-8")
        except (OSError, ValueError) as error:
            sys.exit(f"headless-stream-mute: {source}: {error}; UAPMD {revision}; "
                     f"see {Path(__file__).with_name('README.md')}")


if __name__ == "__main__":
    main()
