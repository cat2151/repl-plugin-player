use crate::{
    config,
    control::{Control, INIT},
    log::Log,
};
use eframe::egui;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

mod console;
mod dock;
pub(crate) use dock::arpeggiator_regression::run as arpeggiator_pane_regression;
pub(crate) use dock::arpeggiator_visualizer_regression::run as arpeggiator_visualizers_regression;
pub(crate) use dock::key_regression::run as keys_regression;
pub(crate) use dock::lissajous_regression::run as lissajous_panes_regression;
pub(crate) use dock::note_flow_regression::run as note_flow_panes_regression;
pub(crate) use dock::regression::run as dock_regression;
pub(crate) use dock::scope_regression::run as scope_panes_regression;
pub(crate) use dock::scope_regression::run_delay as scope_delay_regression;
pub(crate) use dock::script_regression::run as dock_script_ui_regression;
pub(crate) use dock::spectrogram_regression::run as spectrogram_panes_regression;
pub(crate) use dock::spectrum_regression::run as spectrum_panes_regression;
mod clip_panes;
mod dialog;
mod help;
#[cfg(test)]
mod lifecycle_tests;
mod logs;
mod pane_inputs;
#[cfg(test)]
mod pane_load_tests;
mod panes;
mod patch;
mod performance;
mod player_download;
mod recording_monitor;
mod scope_panes;
mod settings;
pub(crate) mod signal_graph;
mod snippet_execution;
mod startup;

/// The main window's title.
const TITLE: &str = "REPL Plugin Player";

pub fn run() -> Result<(), String> {
    let Some(mut instance) = crate::single_instance::start()? else {
        return Ok(());
    };
    let warning = instance.shared.then(crate::single_instance::warning);
    let mut register_window = |cc: &eframe::CreationContext<'_>| instance.register_window(cc);
    let config_path = config::path();
    let (config, mut config_errors) = match &config_path {
        Ok(path) => config::read(path),
        Err(error) => (config::Config::default(), vec![error.clone()]),
    };
    config_errors.extend(crate::keybinds::load());
    let settings = settings::Settings::new(crate::status::path(), config_path);
    let auto = settings.layout_auto;
    let extensions = settings.extensions();
    let (layout_file, layout) = match crate::resources::user_directory() {
        Ok(directory) => {
            let (file, layout) = dock::persist::LayoutFile::open(&directory, auto, extensions);
            (Some(file), layout)
        }
        Err(_) => (None, dock::initial(extensions)),
    };
    let main = match layout_file {
        Some(_) => layout.main,
        None => config.window,
    };
    let mut viewport = egui::ViewportBuilder::default().with_inner_size(main.size);
    if let Some(position) = main.position {
        viewport = viewport.with_position(position);
    }
    eframe::run_native(
        TITLE,
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            let main_window = register_window(cc);
            crate::i18n::fonts(&cc.egui_ctx);
            let mut editor = Editor::new(config_errors, settings, layout_file, layout);
            editor.main_window = main_window;
            editor.open_pane_inputs(crate::status::path().ok());
            editor.dialogs = dialog::Dialogs::starting_with(warning);
            Ok(Box::new(editor))
        }),
    )
    .map_err(|e| e.to_string())?;
    // The new process takes the lock this one leaves.
    drop(instance);
    if crate::script_ui::take_restart_request() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut command = std::process::Command::new(exe);
        command.args(std::env::args_os().skip(1));
        crate::surge_home::restore_for_child(&mut command);
        command.spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}
struct Editor {
    main_window: crate::single_instance::MainWindow,
    control: Option<Control>,
    code: String,
    script_editor: crate::script_editor::ScriptEditor,
    error: String,
    log_path: PathBuf,
    last_observation: Instant,
    performance: performance::Performance,
    timeline: Option<serde_json::Value>,
    signal_graph: Option<repl_extension_api::signal_graph::Graph>,
    /// When `timeline` was read.
    timeline_at: Instant,
    timeline_error: String,
    startup: startup::Startup,
    installer: crate::install::Installer,
    script_ui: crate::script_ui::Renderer,
    snippet_execution: snippet_execution::Pending,
    /// The first cell of the startup code, run once the host is ready; only with the easy style.
    startup_run: Option<crate::execution::Request>,
    layout: dock::Layout,
    pane_collapse: dock::collapse::State,
    /// The layout's source, chosen in the settings; `None` keeps the layout in memory
    /// only.
    layout_file: Option<dock::persist::LayoutFile>,
    layout_picker: dock::picker::Picker,
    preview_inputs: Option<pane_inputs::Selections>,
    config_errors: Vec<String>,
    settings: settings::Settings,
    help: help::Help,
    player_download: player_download::Offer,
    dialogs: dialog::Dialogs,
    /// Set once the first close request has run the script's exit handlers.
    exit_handlers_ran: bool,
    extensions: crate::extension::Extensions,
    scope_panes: scope_panes::ScopePanes,
    clip_panes: clip_panes::ClipPanes,
    pane_inputs: pane_inputs::Store,
    /// `projectLoads` of the last timeline read that had it.
    project_loads: Option<u64>,
    frames: Option<crate::frame_monitor::Monitor>,
}
impl Editor {
    /// `layout` is `layout_file`'s, or the first layout without a file.
    fn new(
        config_errors: Vec<String>,
        settings: settings::Settings,
        layout_file: Option<dock::persist::LayoutFile>,
        layout: dock::Layout,
    ) -> Self {
        crate::script_ui::set_enabled_extensions(&layout.extensions);
        let mut script_editor = crate::script_editor::ScriptEditor::default();
        let code = script_editor.initial_code(settings.easy);
        let startup_run = settings
            .easy
            .then(|| crate::execution::request(&code, 0, 0, crate::execution::Scope::Cell));
        Self {
            main_window: crate::single_instance::MainWindow::default(),
            control: None,
            code,
            script_editor,
            error: String::new(),
            log_path: PathBuf::new(),
            last_observation: Instant::now(),
            performance: performance::Performance::default(),
            timeline: None,
            signal_graph: None,
            timeline_at: Instant::now(),
            timeline_error: String::new(),
            startup: startup::Startup::default(),
            installer: crate::install::Installer::default(),
            script_ui: crate::script_ui::Renderer::default(),
            snippet_execution: snippet_execution::Pending::default(),
            startup_run,
            layout,
            pane_collapse: dock::collapse::State::default(),
            layout_file,
            layout_picker: dock::picker::Picker::default(),
            preview_inputs: None,
            config_errors,
            settings,
            help: help::Help::default(),
            player_download: player_download::Offer::default(),
            dialogs: dialog::Dialogs::default(),
            exit_handlers_ran: false,
            extensions: crate::extension::Extensions::default(),
            scope_panes: scope_panes::ScopePanes::default(),
            clip_panes: clip_panes::ClipPanes::default(),
            pane_inputs: pane_inputs::Store::open(None).0,
            project_loads: None,
            frames: None,
        }
    }
    fn initialize(&mut self) {
        let result = Log::new().and_then(|log| {
            self.log_path = log.path.clone();
            self.frames = Some(crate::frame_monitor::start(&log.path));
            Control::open(log, INIT, false)
        });
        match result {
            Ok(mut control) => {
                control.enable_gui();
                self.control = Some(control);
            }
            Err(error) => self.error = crate::i18n::render("f000", &[("error", error.to_string())]),
        }
    }
    fn refresh_timeline(&mut self) {
        if let Some(control) = &self.control {
            let wants_graph = self.layout.extensions.iter().any(|name| {
                name == crate::extension::SIGNAL_GRAPH
                    || crate::extension::EFFECT_COMPARISONS.contains(&name.as_str())
            });
            match control.read_timeline_with_signal_graph(wants_graph) {
                Ok(mut snapshot) => {
                    self.signal_graph = snapshot
                        .as_object_mut()
                        .and_then(|snapshot| snapshot.remove("signalGraph"))
                        .and_then(|graph| serde_json::from_value(graph).ok());
                    self.timeline = Some(snapshot);
                    self.timeline_at = Instant::now();
                    self.timeline_error.clear();
                }
                Err(error) => {
                    self.timeline = None;
                    self.signal_graph = None;
                    self.timeline_error = error;
                }
            }
            self.follow_timeline();
        }
    }
    fn error(&mut self, stage: &str, error: String) {
        if let Some(control) = &mut self.control {
            let _ = control
                .log
                .event("error", serde_json::json!({"stage":stage,"error":error}));
        }
        self.error = format!("{stage}: {error}");
    }
    /// The queued run, once its overlay has been presented.
    fn run_queued(&mut self, ctx: &egui::Context) {
        if let Some(request) = self.snippet_execution.take_ready(ctx) {
            let _ = self.execute(request);
            self.write_browsed_cell(ctx);
        }
    }
    /// The first close request is held so that the dialogs the exit handlers
    /// show are read before the window closes.
    fn run_exit_handlers_on_close(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if self.exit_handlers_ran || (!close_requested && !crate::script_ui::restart_requested()) {
            return;
        }
        self.exit_handlers_ran = true;
        if let Some(control) = self.control.as_mut().filter(|control| control.ready) {
            if close_requested {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            if let Err(error) = control.run_exit_handlers() {
                self.error(crate::i18n::t("stage_script"), error);
            }
        } else if close_requested {
            return;
        }
        self.dialogs.close_after();
    }
    fn apply_extension_enables(&mut self) {
        for request in crate::script_ui::take_extension_enables() {
            match self.settings.enable_extension(request.view) {
                Ok(()) => crate::script_ui::queue_dialog(request.notice),
                Err(error) => self.error(crate::i18n::t("stage_script"), error),
            }
        }
    }
    fn execute(&mut self, request: crate::execution::Request) -> Result<(), String> {
        self.error.clear();
        let Some(control) = &mut self.control else {
            return Err(crate::i18n::t("m061").into());
        };
        let result = control.run_request(&request);
        if let Err(error) = &result {
            self.error(crate::i18n::t("stage_script"), error.clone());
        }
        if request.scope != crate::keybinds::SCRIPT_SCOPE {
            self.script_editor.executed(request);
        }
        self.refresh_timeline();
        result
    }
    /// Runs the functions `repl.keys.bind` gave the keys pressed in this frame.
    fn run_key_scripts(&mut self, ctx: &egui::Context) {
        let names = ctx.input_mut(crate::keybinds::take_script_presses);
        let ready = self
            .control
            .as_ref()
            .is_some_and(|control| control.ready && !control.stopping)
            && !self.startup.is_preparing()
            && !self.snippet_execution.is_pending();
        if !ready {
            return;
        }
        for name in names {
            let request = crate::keybinds::script_request(&name);
            if self.snippet_execution.presents(&request) {
                self.snippet_execution.queue(request);
                return;
            }
            let _ = self.execute(request);
        }
    }
}
impl eframe::App for Editor {
    fn logic(&mut self, _: &egui::Context, frame: &mut eframe::Frame) {
        self.main_window.activate_on_show(frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        crate::frame_monitor::beat();
        let ctx = ui.ctx().clone();
        let closing = self.exit_handlers_ran
            || ctx.input(|input| input.viewport().close_requested())
            || crate::script_ui::restart_requested();
        if closing {
            self.cancel_layout_preview();
        }
        if !closing && !self.layout_picker.active() && !crate::script_ui::choices::active() {
            if self.script_editor.tab_to_editor(&ctx) {
                self.pane_collapse.reveal_editor();
            }
            self.settings.shortcut(&ctx);
            self.help.shortcut(&ctx, self.script_editor.snippets_open());
            self.run_key_scripts(&ctx);
            self.run_queued(&ctx);
        }
        if !closing
            && !crate::script_ui::choices::active()
            && crate::script_ui::take_layout_history_request()
            && !self.layout_picker.active()
        {
            if let Err(error) = self.open_layout_preview() {
                self.error(crate::i18n::t("layout_history_title"), error);
            }
        }
        self.player_download.update();
        // Present the overlay before synchronous native initialization begins.
        // Keep all native calls on the UI/control thread.
        if self.startup.can_initialize(&ctx) && self.control.is_none() && self.error.is_empty() {
            self.initialize();
        }
        if self.error.is_empty()
            || self
                .control
                .as_ref()
                .is_some_and(|control| control.ready || control.stopping)
        {
            let result = self.control.as_mut().map(Control::poll).transpose();
            if let Err(error) = result {
                self.error(crate::i18n::t("stage_prepare"), error);
            }
        }
        let active = self.snippet_execution.is_pending()
            || ctx.input(|input| !input.events.is_empty() || input.pointer.any_down());
        if let Some(control) = &mut self.control {
            if let Err(error) = control.refresh_catalog_when_idle(active) {
                self.error(crate::i18n::t("stage_prepare"), error);
            }
        }
        if self.last_observation.elapsed() >= Duration::from_millis(100) {
            if let Some(control) = &mut self.control {
                if control.ready {
                    if let Ok(observation) = control.observe("GUI periodic; history snapshot") {
                        self.performance.record(&observation, Instant::now());
                    }
                }
            }
            if self.control.as_ref().is_some_and(|control| control.ready) {
                self.refresh_timeline();
            }
            self.last_observation = Instant::now();
        }
        self.startup.update(
            self.control
                .as_ref()
                .is_some_and(|c| c.ready && !c.stopping),
            !self.error.is_empty() || self.control.as_ref().is_some_and(|c| c.missing_surge),
        );
        if !self.startup.is_preparing() && self.control.as_ref().is_some_and(|c| c.ready) {
            if let Some(request) = self.startup_run.take() {
                self.snippet_execution.queue(request);
            }
        }
        let preparing = self.startup.is_preparing()
            || self.snippet_execution.is_pending()
            || crate::script_ui::choices::active()
            || self.layout_picker.active();
        self.dock(ui, preparing, closing);
        if !preparing && !closing {
            self.update_signal_graph();
        }
        recording_monitor::show(&ctx);
        self.startup.show_overlay(&ctx);
        self.snippet_execution.show_overlay(&ctx);
        if self.layout_picker.active() {
            self.show_layout_preview(&ctx);
        } else {
            self.settings.show(&ctx, &mut self.extensions);
            if let Some(file) = self.layout_file.as_mut() {
                if self.settings.take_layout_switch() {
                    file.switch(&mut self.layout);
                    self.load_layout_inputs();
                }
            }
            self.help.show(&ctx);
        }
        self.player_download.show(&ctx);
        crate::script_ui::choices::show(&ctx);
        self.run_exit_handlers_on_close(&ctx);
        self.apply_extension_enables();
        self.dialogs.show(&ctx);
        ctx.request_repaint_after(Duration::from_millis(16));
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.main_window.unregister();
        self.cancel_layout_preview();
        if self.uses_auto_layout() {
            self.layout.inputs = Some(self.input_places(&self.layout));
        }
        if let Some(file) = &mut self.layout_file {
            if let Err(error) = file.finish(&self.layout) {
                eprintln!("{error}");
                if let Some(control) = &mut self.control {
                    let _ = control.log.event(
                        "layout_history_error",
                        serde_json::json!({ "error": error }),
                    );
                }
            }
        }
        if let Some(control) = &mut self.control {
            let _ = control.close();
        }
    }
}
