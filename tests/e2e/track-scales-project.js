// %% load project
({path}) => repl.project.load(path)

// %% play project
() => {
    uapmd.audio.setEngineEnabled(true);
    uapmd.sequencer.startPlayback();
}

// %% stop project
() => uapmd.sequencer.stopPlayback()
