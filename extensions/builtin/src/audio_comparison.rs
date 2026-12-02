use super::{gain_delta, lissajous_overlay, spectrum_comparison};
use eframe::egui::{self, Ui, Vec2};
use repl_extension_api::{audio::ComparisonFrame, Frame};

pub(crate) fn preview(ui: &mut Ui, frame: Option<&ComparisonFrame>, ja: bool) {
    let viewport = ui.ctx().content_rect();
    let side = ((viewport.width() - 40.0) / 2.0)
        .min((viewport.height() - 96.0) / 2.0)
        .clamp(64.0, 180.0);
    let size = Vec2::splat(side);
    let spectra = frame.and_then(|frame| frame.spectra.as_ref());
    ui.horizontal_top(|ui| {
        preview_cell(
            ui,
            if ja {
                "スペクトラムオーバーレイ"
            } else {
                "Spectrum Overlay"
            },
            size,
            |ui| spectrum_comparison::plot_overlay(ui, spectra, size),
        );
        preview_cell(
            ui,
            if ja {
                "スペクトラム差分"
            } else {
                "Spectrum Delta"
            },
            size,
            |ui| spectrum_comparison::plot_delta(ui, spectra, size),
        );
    });
    ui.horizontal_top(|ui| {
        preview_cell(
            ui,
            if ja {
                "リサジューオーバーレイ"
            } else {
                "Lissajous Overlay"
            },
            size,
            |ui| lissajous_overlay::plot(ui, frame.map(|frame| &frame.lissajous), size),
        );
        preview_cell(ui, "Gain Delta", size, |ui| {
            gain_delta::plot(ui, frame.map_or(&[], |frame| &frame.gain), size);
        });
    });
}

fn preview_cell(ui: &mut Ui, title: &str, size: Vec2, draw: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(size.x);
        ui.add(egui::Label::new(title).truncate());
        draw(ui);
    });
}

pub(super) fn select<'a>(ui: &mut Ui, frame: &'a Frame<'_>) -> Option<&'a ComparisonFrame> {
    let comparison = frame.audio_comparison.as_ref()?;
    let original = comparison.selected.get();
    let mut selected = original;
    ui.horizontal(|ui| {
        for (side, choice) in ["In", "Out"].into_iter().zip(&mut selected) {
            ui.label(side);
            egui::ComboBox::from_id_salt(side)
                .width(
                    ((ui.available_width() - 36.0) / if side == "In" { 2.0 } else { 1.0 })
                        .max(24.0),
                )
                .truncate()
                .selected_text(choice.map_or("—", |i| &comparison.sources[i].label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(choice, None, "—");
                    for (index, source) in comparison.sources.iter().enumerate() {
                        ui.selectable_value(choice, Some(index), &source.label);
                    }
                });
        }
    });
    comparison.selected.set(selected);
    if original == selected {
        comparison.frame
    } else {
        None
    }
}
