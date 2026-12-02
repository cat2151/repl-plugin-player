// %% @text name_try_lissajous_overlay
// @search Lissajous overlay stereo phase リサジュー 重ね合わせ ステレオ 位相
{
    const loopTrack = 0;
    const preset = 'Delay/Rhythmic 1.srgfx';
    include('builtin/lib/effect-comparison.js')({
        view:'builtin/lissajous-overlay',
        instrument:{track:loopTrack, format:'CLAP', plugin:'Surge XT', patch:'patches_factory/Templates/Init Saw.fxp'},
        effect:{format:'CLAP', plugin:'Surge XT Effects', preset, value:preset},
        phrase:'>cg<cg', bpm:120
    });
}
