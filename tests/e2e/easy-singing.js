// The default E2E startup leaves an instrument on track 0. Singing must reach
// the master even when that instrument has no audio input.
// %% sing over the existing instrument
{
    const easy = include('builtin/lib/easy.js').create({
        format:'CLAP', plugin:'Surge XT', bpm:120,
        singer: {querySpeaker:6000, character:'ずんだもん', style:'ノーマル'}
    });
    const track = 0;
    globalThis.easySingingTest = {easy, track};
    const instrument = e2e.instrument();
    const phrase = 'l4 c d e f あいウエ';
    easy.play(phrase);
    easy.play(phrase);
    e2e.assert(e2e.waitFor(() => uapmd.timeline.getState().isPlaying, 45000), 'Singing never started');
    const clips = e2e.clips(track);
    e2e.assert(clips.length === 1 && clips[0].clipType === 'audio' && clips[0].positionSamples === 0,
        'Expected one vocal clip at the beginning');
    e2e.assert(e2e.instrument() === instrument, 'Singing replaced the instrument');
    const peak = e2e.observe(600).peak;
    e2e.assert(peak > 0.001, `The vocal clip did not reach the master (peak ${peak}, ${JSON.stringify(
        include('builtin/lib/plugins.js').connectionsOf(track))})`);
}

// %% a later MIDI call supersedes a pending render
{
    const {easy, track} = easySingingTest;
    easy.play('l4 c e かき');
    easy.play('cde');
    e2e.wait(500);
    const clips = e2e.clips(track);
    e2e.assert(clips.length === 1 && clips[0].clipType === 'midi', 'The canceled vocal replaced MIDI');
}

// %% MIDI and a vocal start on their assigned tracks
{
    const {easy, track:melodyTrack} = easySingingTest;
    const vocalTrack = 1;
    e2e.assert(e2e.same(easy.play('cde', 'l4 c e かき'), [melodyTrack, vocalTrack]), 'Unexpected track assignment');
    e2e.assert(e2e.waitFor(() => uapmd.timeline.getState().isPlaying, 45000), 'Mixed playback never started');
    e2e.assert(e2e.clips(melodyTrack)[0]?.clipType === 'midi'
        && e2e.clips(vocalTrack)[0]?.clipType === 'audio', 'Mixed playback lost a clip');
    delete globalThis.easySingingTest;
}
