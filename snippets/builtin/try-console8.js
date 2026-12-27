// %% @text name_try_console8
// @search Console 8 Airwindows Consolidated console summing submix bus master コンソール サミング サブミックス バス マスター 卓 ドラム シンセ
{
    // Two tracks of their own: the other tracks' plugins are bypassed.
    const drumTrack = 0;
    const synthTrack = 1;
    const song = {
        bpm: 120,
        drum: {kit:'Free Sounds/Programs/Analog Industries/CR-909/main.sfz', mml:'o3 cf+df+cf+df+',
            effect:{format:'CLAP', plugin:'Surge XT Effects', preset:'EQ/Punch.srgfx', value:'EQ/Punch.srgfx'}},
        synth: {format:'CLAP', plugin:'Surge XT', patch:'patches_factory/Templates/Init Saw.fxp', mml:'>cg<cg>cg<cg',
            effect:{format:'CLAP', plugin:'Surge XT Effects', preset:'EQ/Warm.srgfx', value:'EQ/Warm.srgfx'}}
    };
    const demo = include('builtin/lib/tutorial.js');
    const effect = include('builtin/lib/effect.js');
    const {prepareLoopPart, publishLoopParts} = include('builtin/lib/loop.js');
    demo.reset();
    include('builtin/lib/tracks.js').ensure(Math.max(drumTrack, synthTrack));
    const kit = repl.catalogDrumKits().find(k => k.patch === song.drum.kit);
    if (!kit) throw new Error(`No drum kit '${song.drum.kit}' in the patch catalog`);
    demo.prepareInstrument({format:kit.format, pluginId:kit.pluginId, patch:kit.patch, track:drumTrack});
    demo.prepareInstrument({format:song.synth.format, plugin:song.synth.plugin, patch:song.synth.patch, track:synthTrack});
    effect.use({...song.drum.effect, track:drumTrack});
    effect.use({...song.synth.effect, track:synthTrack});
    publishLoopParts({drum:prepareLoopPart(drumTrack, song.drum.mml), synth:prepareLoopPart(synthTrack, song.synth.mml)}, song.bpm, true);
    // What the next cells put Console 8 on: each stage by its name in the effect catalog, and
    // the parameter values at which a stage passes its signal at 0 dB.
    globalThis.tryConsole8 = {
        format:'CLAP', plugin:'Airwindows Consolidated', tracks:[drumTrack, synthTrack],
        stages:{channelIn:'Console8ChannelIn', channelOut:'Console8ChannelOut', subIn:'Console8SubIn',
            subOut:'Console8SubOut', bussIn:'Console8BussIn', bussOut:'Console8BussOut'},
        unity:{'Input Level':0.5011872, 'Output Level':0.5011872, Fader:0.5}
    };
}
// %%
{
    // The plan, nothing changed: `current` is each signal now, `planned` as Console 8 makes it.
    const options = globalThis.tryConsole8;
    if (!options) throw new Error('Run the first cell of this snippet first');
    include('builtin/lib/console8.js').plan(options);
}
// %%
{
    // Set false and run this cell again to hear the song without Console 8, as loud as with it.
    const consoleOn = true;
    // Putting Console 8 on measures the level with and without it over this many loop passes.
    const measuredPasses = 2;
    const options = globalThis.tryConsole8;
    if (!options) throw new Error('Run the first cell of this snippet first');
    const console8 = include('builtin/lib/console8.js');
    uapmd.audio.setEngineEnabled(true);
    if (!uapmd.timeline.getState().isPlaying) uapmd.sequencer.startPlayback();
    let result;
    if (consoleOn) {
        result = console8.match(options, measuredPasses);
        options.offVolumeDb = result.level.dB;
    } else result = console8.remove(options, options.offVolumeDb ?? 0);
    result;
}
