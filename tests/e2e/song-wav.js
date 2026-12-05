// `song-wav`: runs the built-in `try-pattern-song`, presses the Song pane's ▶ and writes the
// master output from just before the press to %LOCALAPPDATA%\repl-plugin-player\song-wav.wav.
// Nothing is checked: the WAV is for listening and analysis.
// Runs beside the GUI's panes (`src/gui/dock/gui_cells.rs`); a `listen` cell returns how many
// milliseconds the GUI runs after it.

// %% pattern snippet
include('builtin/try-pattern-song.js');

// %% audition listen
1500

// %% record
repl.test.recordWav('song-wav.wav')

// %% press play
repl.patternSong.play()

// %% song listen
4000

// %% stop recording
repl.test.stopWav()
