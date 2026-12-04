// %% @text name_try_auto_layout
// @search auto layout project track visualizer note flow oscilloscope lissajous spectrum spectrogram 自動配置 プロジェクト トラック ビジュアライザ
{
    const sequence = repl.sequence.view;
    const tracks = uapmd.sequencer.getTrackInfos().filter(({trackId, nodes}, index) =>
        sequence?.track === index || sequence?.tracks?.includes(index) ||
        nodes.some(node => node.nodeId !== 'builtin:track_gain') ||
        uapmd.timeline.getClips(trackId).length > 0);
    const audioViews = [
        ['builtin/scope', 1],
        ['builtin/lissajous', 1],
        ['builtin/spectrum', 1],
        ['builtin/spectrogram', 1.4]
    ];
    const column = tracks.map(({trackId}) => {
        const {connections} = uapmd.timeline.getTrackGraphConnections(trackId);
        const midiInput = connections?.find(link =>
            link.busType === 'event' && link.source.type === 'graphInput');
        const output = {trackId, direction:'output', bus:0};
        if (midiInput?.target.nodeId) output.midiNodeId = midiInput.target.nodeId;
        const instance = 'auto-layout:' + trackId;
        return {row:[
            {view:'builtin/note-flow', instance, input:{trackId}, width:1.5},
            ...audioViews.map(([view, width]) => ({view, instance, input:output, width}))
        ]};
    });
    const keyboard = repl.ui.listExtensionPanes().filter(({view, instance}) =>
        view === 'builtin/keyboard' && instance === null).map(({view}) => ({view}));
    const editor = {tabs:[{view:'editor', active:true}, {view:'main'}, {view:'console'},
        {view:'timeline'}, {view:'scope'}, {view:'log'}, {view:'reference'}, ...keyboard]};
    repl.ui.replaceLayout(column.length ? {row:[{...editor, width:1}, {column, width:3}]} : editor);
}
