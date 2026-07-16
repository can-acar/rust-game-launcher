use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::thread;

use eframe::egui;

use wgh_core::backend::Backend;
use wgh_core::bootstrap::{self, CheckStatus};
use wgh_core::bottle::{self, Bottle};
use wgh_core::prepare;
use wgh_core::profile::{self, GameProfile};
use wgh_core::run::{self, RunOptions};
use wgh_core::runner::{Runner, RunnerKind};
use wgh_core::Paths;
use wgh_core::SyncMode;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Doctor,
    Bottles,
    Profiles,
}

struct Job {
    rx: Receiver<Result<String, String>>,
}

struct App {
    paths: Paths,
    tab: Tab,
    status: String,
    diagnostics: Vec<bootstrap::Diagnostic>,
    bottles: Vec<Bottle>,
    profiles: Vec<GameProfile>,

    nb_name: String,
    nb_runner: RunnerKind,
    nb_runner_path: String,
    nb_backend: Backend,
    nb_sync: SyncMode,

    run_bottle: String,
    run_exe: String,
    run_hud: bool,
    run_gpu: String,

    np_name: String,
    np_bottle: String,
    np_exe: String,
    np_hud: bool,
    np_gpu: String,

    job: Option<Job>,
}

impl App {
    fn new(paths: Paths) -> Self {
        let mut app = Self {
            paths,
            tab: Tab::Doctor,
            status: "ready".into(),
            diagnostics: Vec::new(),
            bottles: Vec::new(),
            profiles: Vec::new(),
            nb_name: String::new(),
            nb_runner: RunnerKind::Wine,
            nb_runner_path: String::new(),
            nb_backend: Backend::Dxvk,
            nb_sync: SyncMode::Auto,
            run_bottle: String::new(),
            run_exe: String::new(),
            run_hud: false,
            run_gpu: String::new(),
            np_name: String::new(),
            np_bottle: String::new(),
            np_exe: String::new(),
            np_hud: false,
            np_gpu: String::new(),
            job: None,
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.diagnostics = bootstrap::run_doctor();
        match bottle::list(&self.paths) {
            Ok(bottles) => self.bottles = bottles,
            Err(e) => {
                self.bottles = Vec::new();
                self.status = format!("error listing bottles: {}", e);
            }
        }
        match profile::list(&self.paths) {
            Ok(profiles) => self.profiles = profiles,
            Err(e) => {
                self.profiles = Vec::new();
                self.status = format!("error listing profiles: {}", e);
            }
        }
    }

    fn spawn_task<F>(&mut self, label: String, task: F)
    where
        F: FnOnce() -> Result<String, String> + Send + 'static,
    {
        let (tx, rx) = channel();
        thread::spawn(move || {
            let _ = tx.send(task());
        });
        self.status = format!("running: {}", label);
        self.job = Some(Job { rx });
    }

    fn spawn_run(
        &mut self,
        label: String,
        bottle: Bottle,
        runner: Runner,
        backend: Backend,
        exe: PathBuf,
        opts: RunOptions,
    ) {
        self.spawn_task(label, move || {
            run::run_exe(&bottle, &runner, &backend, &exe, &opts)
                .map(|status| match status.code() {
                    Some(code) => format!("game exited (code {})", code),
                    None => "game terminated by signal".to_string(),
                })
                .map_err(|e| e.to_string())
        });
    }

    fn init_bottle(&mut self, name: &str) {
        let bottle = match bottle::load(&self.paths, name) {
            Ok(b) => b,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        let runner = bottle.meta.runner.clone();
        let label = name.to_string();
        self.spawn_task(format!("init {}", name), move || {
            prepare::init_prefix(&bottle, &runner)
                .map(|_| format!("prefix initialized for {}", label))
                .map_err(|e| e.to_string())
        });
    }

    fn setup_wine(&mut self) {
        if !wgh_setup::brew_available() {
            self.status = "Homebrew not found (install from https://brew.sh)".into();
            return;
        }
        self.spawn_task("Homebrew wine".into(), move || {
            wgh_setup::install_wine_brew("wine-stable")
                .map(|status| format!("brew finished (exit {:?})", status.code()))
                .map_err(|e| e.to_string())
        });
    }

    fn setup_dxvk(&mut self, name: &str) {
        let bottle = match bottle::load(&self.paths, name) {
            Ok(b) => b,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        self.spawn_task(format!("DXVK download {}", name), move || {
            wgh_setup::install_dxvk(&bottle)
                .map(|copied| format!("DXVK installed: {}", copied.join(", ")))
                .map_err(|e| e.to_string())
        });
    }

    fn setup_dxmt(&mut self, name: &str) {
        let bottle = match bottle::load(&self.paths, name) {
            Ok(b) => b,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        self.spawn_task(format!("DXMT download {}", name), move || {
            wgh_setup::install_dxmt(&bottle)
                .map(|copied| format!("DXMT installed: {}", copied.join(", ")))
                .map_err(|e| e.to_string())
        });
    }

    fn create_bottle(&mut self) {
        let name = self.nb_name.trim().to_string();
        if name.is_empty() {
            self.status = "bottle name is required".into();
            return;
        }
        let needs_path = matches!(self.nb_runner, RunnerKind::Gptk | RunnerKind::Custom);
        if needs_path && self.nb_runner_path.trim().is_empty() {
            self.status = "runner path is required for gptk/custom".into();
            return;
        }
        let runner = match self.nb_runner {
            RunnerKind::Wine => Runner::wine(),
            RunnerKind::WineStaging => Runner::wine_staging(),
            RunnerKind::Gptk => Runner::gptk(PathBuf::from(self.nb_runner_path.trim())),
            RunnerKind::Custom => Runner::custom(PathBuf::from(self.nb_runner_path.trim())),
        };
        if let Err(e) = self.paths.ensure() {
            self.status = e.to_string();
            return;
        }
        match bottle::create(&self.paths, &name, runner, self.nb_backend, self.nb_sync) {
            Ok(b) => {
                self.status = format!("created bottle '{}'", b.name);
                self.nb_name.clear();
                self.refresh();
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    fn run_exe_quick(&mut self) {
        let name = self.run_bottle.trim().to_string();
        if name.is_empty() {
            self.status = "select a bottle".into();
            return;
        }
        if self.run_exe.trim().is_empty() {
            self.status = "pick an .exe".into();
            return;
        }
        let bottle = match bottle::load(&self.paths, &name) {
            Ok(b) => b,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        let exe = PathBuf::from(self.run_exe.trim());
        let runner = bottle.meta.runner.clone();
        let backend = bottle.meta.backend;
        let opts = RunOptions {
            metal_hud: self.run_hud,
            gpu_limit_mb: parse_gpu(&self.run_gpu),
            sync: bottle.meta.sync,
            log_file: Some(self.paths.logs_dir.join(format!("{}.log", name))),
            ..Default::default()
        };
        self.spawn_run(
            format!("game in {}", name),
            bottle,
            runner,
            backend,
            exe,
            opts,
        );
    }

    fn add_profile(&mut self) {
        let name = self.np_name.trim().to_string();
        let bottle_name = self.np_bottle.trim().to_string();
        let exe = self.np_exe.trim().to_string();
        if name.is_empty() || bottle_name.is_empty() || exe.is_empty() {
            self.status = "name, bottle and exe are required".into();
            return;
        }
        if let Err(e) = self.paths.ensure() {
            self.status = e.to_string();
            return;
        }
        if let Err(e) = bottle::load(&self.paths, &bottle_name) {
            self.status = e.to_string();
            return;
        }
        let mut prof = GameProfile::new(name, bottle_name, PathBuf::from(exe));
        prof.metal_hud = self.np_hud;
        prof.gpu_limit_mb = parse_gpu(&self.np_gpu);
        match profile::save(&self.paths, &prof) {
            Ok(_) => {
                self.status = format!("saved profile '{}'", prof.name);
                self.np_name.clear();
                self.refresh();
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    fn run_profile(&mut self, name: &str) {
        let prof = match profile::load(&self.paths, name) {
            Ok(p) => p,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        let bottle = match bottle::load(&self.paths, &prof.bottle) {
            Ok(b) => b,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        let runner = prof
            .runner
            .clone()
            .unwrap_or_else(|| bottle.meta.runner.clone());
        let backend = prof.backend.unwrap_or(bottle.meta.backend);
        let sync = prof.sync.unwrap_or(bottle.meta.sync);
        let opts = RunOptions {
            args: prof.args.clone(),
            extra_env: prof.env.clone(),
            working_dir: prof.working_dir.clone(),
            metal_hud: prof.metal_hud,
            gpu_limit_mb: prof.gpu_limit_mb,
            sync,
            log_file: Some(self.paths.logs_dir.join(format!("profile-{}.log", name))),
        };
        self.spawn_run(
            format!("profile {}", name),
            bottle,
            runner,
            backend,
            prof.exe.clone(),
            opts,
        );
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let mut finished: Option<String> = None;
        let mut clear = false;
        if let Some(job) = &self.job {
            match job.rx.try_recv() {
                Ok(result) => {
                    finished = Some(match result {
                        Ok(message) => message,
                        Err(e) => format!("error: {}", e),
                    });
                    clear = true;
                }
                Err(TryRecvError::Empty) => ctx.request_repaint(),
                Err(TryRecvError::Disconnected) => {
                    finished = Some("error: background task ended unexpectedly".to_string());
                    clear = true;
                }
            }
        }
        if let Some(message) = finished {
            self.status = message;
        }
        if clear {
            self.job = None;
        }
    }

    fn ui_doctor(&mut self, ui: &mut egui::Ui) {
        ui.heading("Environment");
        ui.add_space(4.0);
        for diag in &self.diagnostics {
            let color = match diag.status {
                CheckStatus::Ok => egui::Color32::from_rgb(0x3c, 0xb3, 0x71),
                CheckStatus::Warn => egui::Color32::from_rgb(0xd9, 0xa4, 0x06),
                CheckStatus::Fail => egui::Color32::from_rgb(0xcc, 0x3b, 0x3b),
            };
            ui.horizontal(|ui| {
                ui.colored_label(color, "\u{25cf}");
                ui.label(format!("{}: {}", diag.label, diag.detail));
            });
        }
    }

    fn ui_bottles(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let idle = self.job.is_none();
            if ui
                .add_enabled(idle, egui::Button::new("Install Wine (Homebrew)"))
                .clicked()
            {
                self.setup_wine();
            }
        });
        ui.separator();
        ui.heading("Create bottle");
        egui::Grid::new("new_bottle").num_columns(2).show(ui, |ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut self.nb_name);
            ui.end_row();

            ui.label("Runner");
            egui::ComboBox::from_id_source("nb_runner")
                .selected_text(runner_kind_label(self.nb_runner))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.nb_runner, RunnerKind::Wine, "wine");
                    ui.selectable_value(
                        &mut self.nb_runner,
                        RunnerKind::WineStaging,
                        "wine-staging",
                    );
                    ui.selectable_value(&mut self.nb_runner, RunnerKind::Gptk, "gptk");
                    ui.selectable_value(&mut self.nb_runner, RunnerKind::Custom, "custom");
                });
            ui.end_row();

            ui.label("Runner path");
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.nb_runner_path);
                if ui.button("Browse\u{2026}").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.nb_runner_path = dir.display().to_string();
                    }
                }
            });
            ui.end_row();

            ui.label("Backend");
            egui::ComboBox::from_id_source("nb_backend")
                .selected_text(self.nb_backend.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.nb_backend, Backend::None, "none");
                    ui.selectable_value(&mut self.nb_backend, Backend::Dxvk, "dxvk");
                    ui.selectable_value(&mut self.nb_backend, Backend::Dxmt, "dxmt");
                    ui.selectable_value(&mut self.nb_backend, Backend::D3dmetal, "d3dmetal");
                });
            ui.end_row();

            ui.label("Sync");
            egui::ComboBox::from_id_source("nb_sync")
                .selected_text(self.nb_sync.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.nb_sync, SyncMode::Auto, "auto");
                    ui.selectable_value(&mut self.nb_sync, SyncMode::Msync, "msync");
                    ui.selectable_value(&mut self.nb_sync, SyncMode::Server, "server");
                });
            ui.end_row();
        });
        if ui.button("Create").clicked() {
            self.create_bottle();
        }

        ui.separator();
        ui.heading("Bottles");
        let busy = self.job.is_some();
        let mut to_remove: Option<String> = None;
        let mut to_init: Option<String> = None;
        let mut to_dxvk: Option<String> = None;
        let mut to_dxmt: Option<String> = None;
        for b in &self.bottles {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{}   (runner={}, backend={})",
                    b.name,
                    b.meta.runner.label(),
                    b.meta.backend.label()
                ));
                if ui.add_enabled(!busy, egui::Button::new("Init")).clicked() {
                    to_init = Some(b.name.clone());
                }
                if ui.add_enabled(!busy, egui::Button::new("DXVK")).clicked() {
                    to_dxvk = Some(b.name.clone());
                }
                if ui.add_enabled(!busy, egui::Button::new("DXMT")).clicked() {
                    to_dxmt = Some(b.name.clone());
                }
                if ui.button("Remove").clicked() {
                    to_remove = Some(b.name.clone());
                }
            });
        }
        if let Some(name) = to_init {
            self.init_bottle(&name);
        }
        if let Some(name) = to_dxvk {
            self.setup_dxvk(&name);
        }
        if let Some(name) = to_dxmt {
            self.setup_dxmt(&name);
        }
        if let Some(name) = to_remove {
            match bottle::remove(&self.paths, &name) {
                Ok(_) => {
                    self.status = format!("removed bottle '{}'", name);
                    self.refresh();
                }
                Err(e) => self.status = e.to_string(),
            }
        }

        ui.separator();
        ui.heading("Quick run (.exe)");
        let names: Vec<String> = self.bottles.iter().map(|b| b.name.clone()).collect();
        egui::Grid::new("quick_run").num_columns(2).show(ui, |ui| {
            ui.label("Bottle");
            egui::ComboBox::from_id_source("run_bottle")
                .selected_text(self.run_bottle.as_str())
                .show_ui(ui, |ui| {
                    for n in &names {
                        ui.selectable_value(&mut self.run_bottle, n.clone(), n);
                    }
                });
            ui.end_row();

            ui.label("Exe");
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.run_exe);
                if ui.button("Browse\u{2026}").clicked() {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("Windows exe", &["exe"])
                        .pick_file()
                    {
                        self.run_exe = file.display().to_string();
                    }
                }
            });
            ui.end_row();

            ui.label("HUD");
            ui.checkbox(&mut self.run_hud, "Metal/DXVK overlay");
            ui.end_row();

            ui.label("GPU limit (MB)");
            ui.text_edit_singleline(&mut self.run_gpu);
            ui.end_row();
        });
        let busy = self.job.is_some();
        if ui.add_enabled(!busy, egui::Button::new("Run")).clicked() {
            self.run_exe_quick();
        }
    }

    fn ui_profiles(&mut self, ui: &mut egui::Ui) {
        ui.heading("Add profile");
        let bottle_names: Vec<String> = self.bottles.iter().map(|b| b.name.clone()).collect();
        egui::Grid::new("new_profile")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut self.np_name);
                ui.end_row();

                ui.label("Bottle");
                egui::ComboBox::from_id_source("np_bottle")
                    .selected_text(self.np_bottle.as_str())
                    .show_ui(ui, |ui| {
                        for n in &bottle_names {
                            ui.selectable_value(&mut self.np_bottle, n.clone(), n);
                        }
                    });
                ui.end_row();

                ui.label("Exe");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.np_exe);
                    if ui.button("Browse\u{2026}").clicked() {
                        if let Some(file) = rfd::FileDialog::new()
                            .add_filter("Windows exe", &["exe"])
                            .pick_file()
                        {
                            self.np_exe = file.display().to_string();
                        }
                    }
                });
                ui.end_row();

                ui.label("HUD");
                ui.checkbox(&mut self.np_hud, "Metal/DXVK overlay");
                ui.end_row();

                ui.label("GPU limit (MB)");
                ui.text_edit_singleline(&mut self.np_gpu);
                ui.end_row();
            });
        if ui.button("Save profile").clicked() {
            self.add_profile();
        }

        ui.separator();
        ui.heading("Profiles");
        let busy = self.job.is_some();
        let mut to_run: Option<String> = None;
        let mut to_remove: Option<String> = None;
        for p in &self.profiles {
            ui.horizontal(|ui| {
                ui.label(format!("{}   (bottle={})", p.name, p.bottle));
                if ui.add_enabled(!busy, egui::Button::new("Run")).clicked() {
                    to_run = Some(p.name.clone());
                }
                if ui.button("Remove").clicked() {
                    to_remove = Some(p.name.clone());
                }
            });
            ui.label(format!("    {}", p.exe.display()));
        }
        if let Some(name) = to_run {
            self.run_profile(&name);
        }
        if let Some(name) = to_remove {
            match profile::remove(&self.paths, &name) {
                Ok(_) => {
                    self.status = format!("removed profile '{}'", name);
                    self.refresh();
                }
                Err(e) => self.status = e.to_string(),
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_job(ctx);

        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Doctor, "Doctor");
                ui.selectable_value(&mut self.tab, Tab::Bottles, "Bottles");
                ui.selectable_value(&mut self.tab, Tab::Profiles, "Profiles");
                ui.separator();
                if ui.button("Refresh").clicked() {
                    self.refresh();
                }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Status:");
                ui.label(self.status.as_str());
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Doctor => self.ui_doctor(ui),
            Tab::Bottles => self.ui_bottles(ui),
            Tab::Profiles => self.ui_profiles(ui),
        });
    }
}

fn runner_kind_label(kind: RunnerKind) -> &'static str {
    match kind {
        RunnerKind::Wine => "wine",
        RunnerKind::WineStaging => "wine-staging",
        RunnerKind::Gptk => "gptk",
        RunnerKind::Custom => "custom",
    }
}

fn parse_gpu(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        trimmed.parse().ok()
    }
}

fn main() -> eframe::Result<()> {
    let paths = match Paths::resolve() {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("wgh-gui: could not resolve application directories: {}", e);
            std::process::exit(1);
        }
    };
    if let Err(e) = paths.ensure() {
        eprintln!("wgh-gui: could not create application directories: {}", e);
        std::process::exit(1);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Windows Game Helper",
        options,
        Box::new(move |_cc| Ok(Box::new(App::new(paths)) as Box<dyn eframe::App>)),
    )
}
