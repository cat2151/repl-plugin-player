// %% @text name_try_gain_delta
// @search gain delta level dB difference ゲイン レベル 差分 音量 エフェクト 前後
{
    const loopTrack = 0;
    const preset = 'Delay/Rhythmic 1.srgfx';
    include('builtin/lib/effect-comparison.js')({
        view:'builtin/gain-delta',
        instrument:{track:loopTrack, format:'CLAP', plugin:'Surge XT', patch:'patches_factory/Templates/Init Saw.fxp'},
        effect:{format:'CLAP', plugin:'Surge XT Effects', preset, value:preset},
        phrase:'>cg<cg', bpm:120
    });
}
