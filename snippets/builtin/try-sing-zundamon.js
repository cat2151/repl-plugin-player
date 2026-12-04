// %% @text name_try_sing_zundamon
// @search voicevox zunda zundamon song sing ずんだもん どんぐりころころ 歌声
{
    repl.ui.showPane('timeline');
    // VOICEVOX engine port: voicevox_port in cat-smf-editor's settings.toml
    const input = 'ggeefedcどんぐりころころ';
    const vocalTrack = 1;
    const startMeasure = 1;
    include('builtin/lib/voicevox.js').play(input, {
        track: vocalTrack, measure: startMeasure, querySpeaker: 6000,
        character: 'ずんだもん', style: 'ノーマル', loop: true, replace: true
    });
}
