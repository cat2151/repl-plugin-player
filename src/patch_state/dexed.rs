//! Dexed cartridge programs, sent to the running instance as a single voice
//! SysEx instead of a state file.
use cmrt_core::dx7;
use std::path::Path;

/// The program's single voice SysEx, read from its cartridge file.
pub(super) fn voice(path: &Path) -> Result<Vec<u8>, String> {
    let program =
        dx7::parse_cartridge_patch_path(&path.to_string_lossy()).map_err(|e| format!("{e:#}"))?;
    let file = Path::new(&program.cartridge_path);
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let cartridge =
        dx7::parse_dx7_cartridge(bytes).map_err(|e| format!("{}: {e:#}", file.display()))?;
    Ok(dx7::single_voice_sysex(&cartridge, program.program_index))
}
