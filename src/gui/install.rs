//! The dialog that installs Surge XT, shared with cat-plugin-player, and its place in the
//! preparation of the host.
use super::Editor;
use crate::{host as ffi, i18n::t};
use eframe::egui;

#[path = "../../../cat-plugin-player/shared/first_instrument_install.rs"]
#[allow(dead_code)] // This app learns from its init script, not from a scan, what is missing.
mod shared;

/// What `Control` and the editor know of the instrument the init script needs.
#[derive(Clone, Copy, Default)]
struct Preparation {
    missing: bool,
    ready: bool,
    failed: bool,
}

struct Shown {
    rescan: bool,
    /// The dialog was drawn in this frame, also when the same frame closed it.
    drawn: bool,
}

pub(super) struct Installer {
    dialog: shared::FirstInstrument,
    /// The dialog was offered for the scan that found nothing, so closing it lasts until
    /// the next scan.
    offered: bool,
    /// An install succeeded and the host prepares again.
    loading: bool,
}

impl Installer {
    pub fn new(japanese: bool) -> Self {
        let mut dialog = shared::FirstInstrument::default();
        dialog.set_japanese(japanese);
        Self {
            dialog,
            offered: false,
            loading: false,
        }
    }

    fn show(&mut self, ctx: &egui::Context, state: Preparation) -> Shown {
        // The dialog would hide the error.
        if (state.ready || state.failed) && std::mem::take(&mut self.loading) {
            self.dialog.finish_loading();
        }
        if !state.missing {
            self.offered = false;
        } else if !self.offered && !state.failed {
            self.offered = true;
            self.loading = false;
            self.dialog.offer();
        }
        let open = self.dialog.dialog_open();
        // `finish_loading` ends the last step, because only this app knows when it is ready.
        let rescan = matches!(self.dialog.show(ctx, false), Some(Ok(())));
        if rescan {
            self.loading = true;
            self.offered = false;
        }
        Shown {
            rescan,
            drawn: open || self.dialog.dialog_open(),
        }
    }

    /// The way back to the dialog after it was closed; true asks for a new scan.
    pub fn buttons(&mut self, ui: &mut egui::Ui, missing: bool) -> bool {
        if !missing {
            return false;
        }
        ui.label(t("install_missing"));
        let running = self.dialog.running();
        let mut rescan = false;
        ui.horizontal_wrapped(|ui| {
            let button = |key| egui::Button::new(t(key));
            if ui.add_enabled(!running, button("install_show")).clicked() {
                self.dialog.offer();
            }
            rescan = ui.add_enabled(!running, button("install_rescan")).clicked();
            if running {
                ui.spinner();
            }
        });
        if rescan {
            self.offered = false;
        }
        rescan
    }
}

impl Editor {
    /// The installer's dialog, or else the overlay of the preparation.
    pub(super) fn show_preparation(&mut self, ctx: &egui::Context) {
        let control = self.control.as_ref();
        let state = Preparation {
            missing: control.is_some_and(|c| c.missing_surge),
            ready: control.is_some_and(|c| c.ready),
            failed: !self.error.is_empty(),
        };
        self.show_preparation_of(ctx, state);
    }

    fn show_preparation_of(&mut self, ctx: &egui::Context, state: Preparation) {
        let shown = self.installer.show(ctx, state);
        if shown.rescan {
            self.rescan_surge();
        }
        if !shown.drawn {
            self.startup.show_overlay(ctx);
        }
    }

    pub(super) fn rescan_surge(&mut self) {
        self.error.clear();
        if let Some(control) = &mut self.control
            && let Err(error) = control.retry_surge()
        {
            self.error = error;
        }
    }
}

#[cfg(test)]
mod tests;
