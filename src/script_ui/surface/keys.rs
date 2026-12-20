//! The computer keyboard as input of a surface, while its pane has the focus.
use eframe::egui::{self, Event, Key};

/// The id the focus of the pane of surface `id` is on.
pub(crate) fn focus_id(id: &str) -> egui::Id {
    egui::Id::unique(("script-surface-focus", id))
}

/// Makes `area` the pane's place in egui's focus order; to be called before the widgets in
/// it. In an OS window of its own the pane has the focus unless something else there takes
/// it, so it can be played as soon as it opens.
pub(super) fn offer_focus(ui: &egui::Ui, focus: egui::Id, area: egui::Rect) {
    ui.interact(area, focus, egui::Sense::FOCUSABLE);
    let own_window = ui.ctx().viewport_id() != egui::ViewportId::ROOT;
    if own_window && ui.is_enabled() && ui.memory(|memory| memory.focused().is_none()) {
        ui.memory_mut(|memory| memory.request_focus(focus));
    }
}

/// Whether the pane has the focus, which a press in it gives it. egui takes the focus back
/// when the click ends, so the release gives it again.
pub(super) fn has_focus(
    ui: &egui::Ui,
    focus: egui::Id,
    can_press: impl Fn(egui::Pos2) -> bool,
) -> bool {
    let at = ui.input(|input| {
        let pointer = &input.pointer;
        let clicking = pointer.any_pressed() || pointer.any_released();
        pointer.interact_pos().filter(|_| clicking)
    });
    let pressed = at.is_some_and(can_press);
    ui.memory_mut(|memory| {
        if pressed && !memory.has_focus(focus) {
            memory.request_focus(focus);
        }
        // The arrow keys and Tab would hand the focus to a widget.
        let filter = egui::EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: false,
        };
        memory.set_focus_lock_filter(focus, filter);
        memory.has_focus(focus)
    })
}

/// The held keys: where each is on the keyboard, and its name when it was pressed. Shift
/// changes the name a key has when it is released.
#[derive(Default)]
pub(super) struct Held(Vec<(Key, &'static str)>);

impl Held {
    /// Passes each key pressed without modifiers in `events`, and the release of those, to
    /// `emit` as `(kind, key)`.
    pub(super) fn take(&mut self, events: &[Event], mut emit: impl FnMut(&str, &str)) {
        for event in events {
            let Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } = event
            else {
                continue;
            };
            let place = physical_key.unwrap_or(*key);
            let held = self.0.iter().position(|(held, _)| *held == place);
            match (pressed, held) {
                (true, None) if !repeat && !modifiers.any() => {
                    let name = key.symbol_or_name();
                    self.0.push((place, name));
                    emit("keydown", name);
                }
                (false, Some(index)) => emit("keyup", self.0.remove(index).1),
                _ => {}
            }
        }
    }

    pub(super) fn release(&mut self, mut emit: impl FnMut(&str, &str)) {
        for (_, name) in self.0.drain(..) {
            emit("keyup", name);
        }
    }
}

#[cfg(test)]
mod tests;
