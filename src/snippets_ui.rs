use crate::{
    execution::{self, Scope},
    keybinds::{self, Command},
    snippets::{Library, Snippet},
};
use eframe::egui;

pub(crate) mod filter;
use filter::Filter;

#[derive(Default)]
pub struct SnippetsPanel {
    pub library: Library,
    open: bool,
    entries: Vec<Snippet>,
    filter: String,
    search: Filter,
    name: String,
    error: String,
    notice: String,
    highlight: crate::syntax_highlight::JavaScriptHighlight,
    preview: Option<usize>,
    scroll_to_preview: bool,
    pointer: Option<egui::Pos2>,
    focus_filter: bool,
    /// The `snippets` key was pressed: open on the next [`Self::show`].
    requested: bool,
}

#[cfg(test)]
#[path = "snippets_ui_tests.rs"]
mod tests;

impl SnippetsPanel {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Consumes the `snippets` key wherever the focus is; the window opens on the next
    /// [`Self::show`].
    pub fn take_shortcut(&mut self, ctx: &egui::Context) -> bool {
        let pressed = ctx.input_mut(|input| keybinds::consume(input, Command::Snippets));
        self.requested |= pressed;
        pressed
    }

    pub fn initial(&mut self, easy: bool) -> String {
        match self.library.initial(easy) {
            Ok(code) => code,
            Err(error) => {
                self.error = error;
                String::new()
            }
        }
    }

    fn refresh(&mut self) {
        self.preview = None;
        match self.library.load() {
            Ok(entries) => {
                self.entries = entries;
                self.error.clear();
            }
            Err(error) => {
                self.entries.clear();
                self.error = error;
            }
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        code: &str,
        caret: usize,
        ready: bool,
    ) -> Option<Snippet> {
        let shortcut = std::mem::take(&mut self.requested);
        let filter_id = egui::Id::unique("snippet_filter");
        if ui.button(crate::i18n::t("m022")).clicked() || shortcut {
            if !self.open {
                self.open = true;
                self.filter.clear();
                self.refresh();
            }
            self.focus_filter = true;
        }
        if !self.error.is_empty() && !self.open {
            ui.colored_label(
                ui.visuals().error_fg_color,
                &*crate::screen_text::mask(&self.error),
            );
        }
        if self.open && Self::take_close(ui.ctx()) {
            self.open = false;
        }
        if self.open && Self::take_filter_key(ui.ctx()) {
            ui.memory_mut(|memory| memory.request_focus(filter_id));
        }
        let mut chosen = None;
        if self.open && ui.memory(|memory| memory.has_focus(filter_id)) {
            chosen = self.keyboard(ui.ctx(), ready);
        }
        let mut open = self.open;
        let viewport = ui.ctx().content_rect();
        let width = viewport.width().min(960.0);
        egui::Window::new(crate::i18n::t("m022"))
            .id(egui::Id::unique("snippet_window"))
            .open(&mut open)
            .fixed_rect(egui::Rect::from_min_size(
                egui::pos2(viewport.center().x - width / 2.0, viewport.top()),
                egui::vec2(width, viewport.height()),
            ))
            .collapsible(false)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::t("m024"));
                    let filter = ui.add(egui::TextEdit::singleline(&mut self.filter).id(filter_id));
                    self.update_preview();
                    if !self.search.is_valid() {
                        ui.painter().rect_stroke(
                            filter.rect,
                            2.0,
                            egui::Stroke::new(1.0, ui.visuals().error_fg_color),
                            egui::StrokeKind::Inside,
                        );
                    }
                    // A window's first frame drops focus requests, so keep asking until it holds.
                    if self.focus_filter {
                        if filter.has_focus() {
                            self.focus_filter = false;
                        } else {
                            filter.request_focus();
                        }
                    }
                    if ui.button(crate::i18n::t("m025")).clicked() {
                        self.refresh();
                    }
                });
                if !ready {
                    ui.weak(crate::i18n::t("m026"));
                }
                egui::Panel::bottom("snippets_footer")
                    .frame(egui::Frame::NONE)
                    .resizable(false)
                    .show(ui, |ui| self.footer(ui, code, caret));
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        chosen = chosen.take().or(self.browser(ui, ready));
                    });
            });
        self.open = open && chosen.is_none();
        chosen
    }

    /// The up/down and page keys in the focused filter move the preview through
    /// matching rows; the run key inserts and runs it. Consumed before the filter's TextEdit
    /// would move its cursor or drop focus.
    fn keyboard(&mut self, ctx: &egui::Context, ready: bool) -> Option<Snippet> {
        let (up, down, page_up, page_down, enter) = ctx.input_mut(|input| {
            (
                keybinds::consume(input, Command::SnippetUp),
                keybinds::consume(input, Command::SnippetDown),
                keybinds::consume(input, Command::SnippetPageUp),
                keybinds::consume(input, Command::SnippetPageDown),
                keybinds::consume(input, Command::SnippetRun),
            )
        });
        self.update_preview();
        let visible: Vec<usize> = (0..self.entries.len())
            .filter(|&i| self.search.matches(&self.entries[i]))
            .collect();
        if up || down || page_up || page_down {
            let forward = down || page_down;
            let step = if page_up || page_down { 10 } else { 1 };
            let position = self
                .preview
                .and_then(|index| visible.iter().position(|&i| i == index));
            let next = match (position, forward) {
                (None, true) => visible.first(),
                (None, false) => visible.last(),
                (Some(p), true) => visible.get((p + step).min(visible.len() - 1)),
                (Some(p), false) => visible.get(p.saturating_sub(step)),
            };
            if let Some(&index) = next {
                self.preview = Some(index);
                self.scroll_to_preview = true;
            }
        }
        let snippet = self.preview.and_then(|index| self.entries.get(index))?;
        (enter && ready && !snippet.code.trim().is_empty()).then(|| snippet.clone())
    }

    /// Consumes the close key unless a modal (help, settings) is on top; that modal closes first.
    fn take_close(ctx: &egui::Context) -> bool {
        ctx.memory(|memory| memory.top_modal_layer()).is_none()
            && ctx.input_mut(|input| keybinds::consume(input, Command::SnippetClose))
    }

    /// Consumes the filter key unless another text field (not the code editor)
    /// has focus, where that key is ordinary text.
    fn take_filter_key(ctx: &egui::Context) -> bool {
        let typing = ctx.memory(|memory| memory.focused()).is_some_and(|id| {
            id != egui::Id::unique("script_text") && egui::TextEdit::load_state(ctx, id).is_some()
        });
        if typing {
            return false;
        }
        ctx.input_mut(|input| keybinds::consume(input, Command::SnippetFilter))
    }

    fn footer(&mut self, ui: &mut egui::Ui, code: &str, caret: usize) {
        ui.separator();
        ui.label(crate::i18n::t("m027"));
        ui.horizontal(|ui| {
            ui.label(crate::i18n::t("m028"));
            ui.add(egui::TextEdit::singleline(&mut self.name).id(egui::Id::unique("snippet_name")));
            if ui.button(crate::i18n::t("m029")).clicked() {
                let cell = execution::request(code, caret, caret, Scope::Cell);
                match self.library.save(&self.name, &cell.code) {
                    Ok(path) => {
                        self.notice =
                            crate::i18n::render("f012", &[("arg0", format!("{}", path.display()))]);
                        self.name.clear();
                        self.refresh();
                    }
                    Err(error) => self.error = error,
                }
            }
        });
        let mask = crate::screen_text::mask;
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &*mask(&self.error));
        }
        if !self.notice.is_empty() {
            ui.label(&*mask(&self.notice));
        }
    }

    #[cfg(test)]
    fn matches_filter(snippet: &Snippet, query: &str) -> bool {
        let mut filter = Filter::default();
        filter.update(query);
        filter.matches(snippet)
    }

    fn update_preview(&mut self) {
        let changed = self.search.update(&self.filter);
        if changed
            || self.preview.is_none_or(|index| {
                self.entries
                    .get(index)
                    .is_none_or(|snippet| !self.search.matches(snippet))
            })
        {
            self.preview = self
                .entries
                .iter()
                .position(|snippet| self.search.matches(snippet));
            self.scroll_to_preview = true;
        }
    }

    fn browser(&mut self, ui: &mut egui::Ui, ready: bool) -> Option<Snippet> {
        self.update_preview();
        // A resting pointer must not take the preview back from the arrow keys.
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let moved = std::mem::replace(&mut self.pointer, pointer) != pointer;
        let rows: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, snippet)| self.search.matches(snippet))
            .map(|(index, snippet)| (index, snippet_label(ui, snippet)))
            .collect();
        let spacing = ui.spacing();
        let row_padding = 2.0 * spacing.button_padding.x + spacing.scroll.allocated_width();
        let rect = ui.available_rect_before_wrap();
        let gap = spacing.item_spacing.x.min(rect.width());
        let list_width = rows
            .iter()
            .map(|(_, label)| {
                label
                    .clone()
                    .into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::TextStyle::Button,
                    )
                    .size()
                    .x
                    + row_padding
            })
            .fold(0.0, f32::max)
            .ceil()
            .min((rect.width() - gap) / 2.0);
        let preview_left = rect.left() + list_width + gap;
        let [mut list, mut preview] = [
            egui::Rect::from_min_max(
                rect.min,
                egui::pos2(rect.left() + list_width, rect.bottom()),
            ),
            egui::Rect::from_min_max(egui::pos2(preview_left, rect.top()), rect.max),
        ]
        .map(|rect| {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down_justified(egui::Align::LEFT)),
            );
            child.set_clip_rect(child.clip_rect().intersect(rect));
            child.set_width(rect.width());
            child
        });

        let mut chosen = None;
        let height = rect.height();
        if !rows.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("snippets_list")
                .max_height(height)
                .auto_shrink([false, false])
                .show(&mut list, |ui| {
                    for (index, label) in rows {
                        let snippet = &self.entries[index];
                        let response = ui.add_enabled(
                            ready && !snippet.code.trim().is_empty(),
                            egui::Button::new(label)
                                .wrap()
                                .selected(self.preview == Some(index)),
                        );
                        if self.preview == Some(index)
                            && std::mem::take(&mut self.scroll_to_preview)
                        {
                            response.scroll_to_me(None);
                        }
                        if moved && response.contains_pointer() && self.preview != Some(index) {
                            self.preview = Some(index);
                            ui.ctx().request_repaint();
                        }
                        if response.clicked() {
                            chosen = Some(snippet.clone());
                        }
                    }
                });
        }
        let preview_margin = 6.0;
        egui::Frame::new()
            .fill(crate::syntax_highlight::BACKGROUND)
            .inner_margin(preview_margin)
            .show(&mut preview, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt(("snippet_preview", self.preview))
                    .max_height((height - 2.0 * preview_margin).max(0.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(snippet) = self.preview.and_then(|i| self.entries.get(i)) {
                            ui.label(format!("{}.js", snippet.name));
                            let mut job = self.highlight.layout(
                                &snippet.code,
                                egui::TextStyle::Monospace.resolve(ui.style()),
                            );
                            // Lay out the code before Label can justify it to the column width.
                            job.wrap.max_width = ui.available_width();
                            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                            ui.label(galley);
                        }
                    });
            });
        ui.advance_cursor_after_rect(rect);
        chosen
    }
}

fn snippet_label(ui: &egui::Ui, snippet: &Snippet) -> egui::WidgetText {
    if snippet.group == "Built-in" {
        return crate::i18n::snippet_name(&snippet.name).into();
    }
    if snippet.group == "User" {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let mut job = egui::text::LayoutJob::simple(
            "User · ".to_owned(),
            font.clone(),
            ui.visuals().hyperlink_color,
            f32::INFINITY,
        );
        job.append(
            &snippet.name,
            0.0,
            egui::TextFormat::simple(font, egui::Color32::PLACEHOLDER),
        );
        return job.into();
    }
    snippet.name.as_str().into()
}
