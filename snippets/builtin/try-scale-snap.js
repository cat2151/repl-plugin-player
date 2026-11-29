// @search scale snap pitch quantize pentatonic hum MIDI スケール 吸着 音程 ペンタトニック 鼻歌
// %% @text name_try_scale_snap
{
    const inputTrack = 0;
    const outputTrack = 1;
    const root = 9; // A; C = 0
    const scales = [
        {label:repl.text('scale_minor_pentatonic'), intervals:[0, 3, 5, 7, 10]},
        {label:repl.text('scale_major_pentatonic'), intervals:[0, 2, 4, 7, 9]},
        {label:repl.text('scale_natural_minor'), intervals:[0, 2, 3, 5, 7, 8, 10]},
        {label:repl.text('scale_major'), intervals:[0, 2, 4, 5, 7, 9, 11]}
    ];
    const scale = 0;
    include('builtin/lib/scale-snap.js').open({inputTrack, outputTrack, root, scales, scale});
}
