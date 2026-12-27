// @search arpeggiator arpeggio arp realtime アルペジエーター アルペジオ
// %% @text name_try_arpeggiator_realtime
{
    const arpTrack = 0;
    const progression = 'Isus4-I';
    include('builtin/lib/plugins.js').ensureInstrument(arpTrack, {format:'CLAP', plugin:'Surge XT'});
    include('builtin/lib/arpeggiator.js').open(arpTrack, {key:0, base:'majorPentatonic', type:'up',
        octaves:1, offset:0, bpm:120, noteValue:120, velocity:100, progression}, 'realtime');
}
