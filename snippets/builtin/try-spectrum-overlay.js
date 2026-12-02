// %% @text name_try_spectrum_overlay
// @search spectrum overlay FFT before after スペクトラム 重ね合わせ エフェクト 前後
{
    const loopTrack = 0;
    const preset = 'Delay/Rhythmic 1.srgfx';
    include('builtin/lib/effect-comparison.js')({
        view:'builtin/spectrum-overlay',
        instrument:{track:loopTrack, format:'CLAP', plugin:'Surge XT', patch:'patches_factory/Templates/Init Saw.fxp'},
        effect:{format:'CLAP', plugin:'Surge XT Effects', preset, value:preset},
        phrase:'>cg<cg', bpm:120
    });
}
