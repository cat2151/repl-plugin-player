// @search solo mute track ソロ ミュート 無音
// %% @text name_set_solo_mute
// @text solo_mute_comment
{
    const soloTracks = [0];
    const muteTracks = [1];
    const tracks = uapmd.sequencer.getTrackInfos();
    for (const track of [...soloTracks, ...muteTracks]) include('builtin/lib/tracks.js').idOf(track);
    tracks.map(({trackId}, track) => __replCall('timeline.trackMix', {trackId,
        solo:soloTracks.includes(track), muted:muteTracks.includes(track)}));
}
