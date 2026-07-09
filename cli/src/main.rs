use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{ExitCode, ExitStatus};

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};

use wgh_core::backend::Backend;
use wgh_core::bootstrap::{self, CheckStatus};
use wgh_core::bottle;
use wgh_core::prepare;
use wgh_core::profile::{self, GameProfile};
use wgh_core::recipe;
use wgh_core::run::{self, RunOptions};
use wgh_core::runner::Runner;
use wgh_core::Paths;
use wgh_core::SyncMode;

#[derive(Parser)]
#[command(
    name = "wgh",
    version,
    about = "Run Windows games on macOS Apple Silicon by orchestrating Wine + DXVK/DXMT/D3DMetal"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Doctor,
    Bottle {
        #[command(subcommand)]
        action: BottleAction,
    },
    Run(RunArgs),
    Install(InstallArgs),
    Import(ImportArgs),
    Steam {
        #[command(subcommand)]
        action: SteamAction,
    },
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    Setup {
        #[command(subcommand)]
        action: SetupAction,
    },
    Recipe {
        #[command(subcommand)]
        action: RecipeAction,
    },
}

#[derive(Subcommand)]
enum BottleAction {
    Create {
        name: String,
        #[arg(long, value_enum, default_value_t = RunnerArg::Wine)]
        runner: RunnerArg,
        #[arg(long)]
        runner_path: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = BackendArg::Dxvk)]
        backend: BackendArg,
        #[arg(long, value_enum, default_value_t = SyncArg::Auto)]
        sync: SyncArg,
    },
    List,
    Remove {
        name: String,
    },
    Init {
        name: String,
    },
    InstallDxvk {
        name: String,
        #[arg(long)]
        from: PathBuf,
    },
    InstallDxmt {
        name: String,
        #[arg(long)]
        from: PathBuf,
    },
}

#[derive(Subcommand)]
enum SteamAction {
    Install {
        bottle: String,
        setup: PathBuf,
    },
    Launch {
        bottle: String,
        #[arg(long)]
        hud: bool,
        #[arg(long)]
        gpu_limit: Option<u64>,
    },
}

#[derive(Subcommand)]
enum ProfileAction {
    Add {
        name: String,
        #[arg(long)]
        bottle: String,
        #[arg(long)]
        exe: PathBuf,
        #[arg(long, value_enum)]
        backend: Option<BackendArg>,
        #[arg(long)]
        hud: bool,
        #[arg(long)]
        gpu_limit: Option<u64>,
        #[arg(long, value_enum)]
        sync: Option<SyncArg>,
        #[arg(long = "env", value_parser = parse_kv)]
        env: Vec<(String, String)>,
        #[arg(last = true)]
        args: Vec<String>,
    },
    List,
    Run {
        name: String,
    },
    Remove {
        name: String,
    },
}

#[derive(Subcommand)]
enum SetupAction {
    Wine {
        #[arg(long, default_value = "wine-stable")]
        cask: String,
    },
    Dxvk {
        bottle: String,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        sha256: Option<String>,
    },
    Dxmt {
        bottle: String,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        sha256: Option<String>,
    },
    All {
        bottle: String,
        #[arg(long, default_value = "wine-stable")]
        cask: String,
        #[arg(long)]
        dxvk_tag: Option<String>,
        #[arg(long)]
        dxvk_sha256: Option<String>,
        #[arg(long)]
        dxmt_tag: Option<String>,
        #[arg(long)]
        dxmt_sha256: Option<String>,
    },
}

#[derive(Subcommand)]
enum RecipeAction {
    List,
    Show { name: String },
    Apply { bottle: String, name: String },
}

#[derive(Args)]
struct RunArgs {
    bottle: String,
    exe: PathBuf,
    #[arg(long)]
    hud: bool,
    #[arg(long)]
    gpu_limit: Option<u64>,
    #[arg(long, value_enum)]
    sync: Option<SyncArg>,
    #[arg(last = true)]
    game_args: Vec<String>,
}

#[derive(Args)]
struct InstallArgs {
    bottle: String,
    setup: PathBuf,
    #[arg(long)]
    hud: bool,
}

#[derive(Args)]
struct ImportArgs {
    bottle: String,
    folder: PathBuf,
}

#[derive(Clone, ValueEnum)]
enum RunnerArg {
    Wine,
    WineStaging,
    Gptk,
    Custom,
}

#[derive(Clone, ValueEnum)]
enum BackendArg {
    None,
    Dxvk,
    Dxmt,
    D3dmetal,
}

#[derive(Clone, ValueEnum)]
enum SyncArg {
    Auto,
    Msync,
    Server,
}

fn to_sync(arg: &SyncArg) -> SyncMode {
    match arg {
        SyncArg::Auto => SyncMode::Auto,
        SyncArg::Msync => SyncMode::Msync,
        SyncArg::Server => SyncMode::Server,
    }
}

fn to_runner(arg: RunnerArg, path: Option<PathBuf>) -> Result<Runner> {
    Ok(match arg {
        RunnerArg::Wine => Runner::wine(),
        RunnerArg::WineStaging => Runner::wine_staging(),
        RunnerArg::Gptk => {
            Runner::gptk(path.context("--runner-path is required when --runner gptk")?)
        }
        RunnerArg::Custom => {
            Runner::custom(path.context("--runner-path is required when --runner custom")?)
        }
    })
}

fn to_backend(arg: &BackendArg) -> Backend {
    match arg {
        BackendArg::None => Backend::None,
        BackendArg::Dxvk => Backend::Dxvk,
        BackendArg::Dxmt => Backend::Dxmt,
        BackendArg::D3dmetal => Backend::D3dmetal,
    }
}

fn parse_kv(
    raw: &str,
) -> std::result::Result<(String, String), Box<dyn std::error::Error + Send + Sync + 'static>> {
    match raw.split_once('=') {
        Some((key, value)) => Ok((key.to_string(), value.to_string())),
        None => Err(format!("expected KEY=VALUE, got '{}'", raw).into()),
    }
}

fn report_status(label: &str, status: &ExitStatus) {
    match status.code() {
        Some(0) => println!("{} exited normally", label),
        Some(code) => println!("{} exited with code {}", label, code),
        None => println!("{} was terminated by a signal", label),
    }
}

fn exit_code_from(status: &ExitStatus) -> ExitCode {
    match status.code() {
        Some(code) if (0..=255).contains(&code) => ExitCode::from(code as u8),
        _ => ExitCode::FAILURE,
    }
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    let cli = Cli::parse();
    match dispatch(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {:#}", e);
            ExitCode::FAILURE
        }
    }
}

fn dispatch(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Doctor => {
            for diag in bootstrap::run_doctor() {
                let mark = match diag.status {
                    CheckStatus::Ok => "[ ok ]",
                    CheckStatus::Warn => "[warn]",
                    CheckStatus::Fail => "[fail]",
                };
                println!("{} {:<18} {}", mark, diag.label, diag.detail);
            }
            Ok(ExitCode::SUCCESS)
        }

        Command::Bottle { action } => dispatch_bottle(action),

        Command::Run(args) => {
            let paths = Paths::resolve()?;
            paths.ensure()?;
            let bottle = bottle::load(&paths, &args.bottle)?;
            let sync = args.sync.map(|s| to_sync(&s)).unwrap_or(bottle.meta.sync);
            let opts = RunOptions {
                args: args.game_args,
                extra_env: BTreeMap::new(),
                working_dir: None,
                metal_hud: args.hud,
                gpu_limit_mb: args.gpu_limit,
                sync,
                log_file: Some(paths.logs_dir.join(format!("{}.log", args.bottle))),
            };
            let status = run::run_exe(
                &bottle,
                &bottle.meta.runner,
                &bottle.meta.backend,
                &args.exe,
                &opts,
            )?;
            report_status("game", &status);
            Ok(exit_code_from(&status))
        }

        Command::Install(args) => {
            let paths = Paths::resolve()?;
            paths.ensure()?;
            let bottle = bottle::load(&paths, &args.bottle)?;
            let opts = RunOptions {
                metal_hud: args.hud,
                log_file: Some(paths.logs_dir.join(format!("{}-install.log", args.bottle))),
                ..Default::default()
            };
            let status = run::run_exe(
                &bottle,
                &bottle.meta.runner,
                &bottle.meta.backend,
                &args.setup,
                &opts,
            )?;
            report_status("installer", &status);
            println!(
                "once installed, register the game: wgh profile add <name> --bottle {} --exe <path-to-game.exe>",
                args.bottle
            );
            Ok(exit_code_from(&status))
        }

        Command::Import(args) => {
            let paths = Paths::resolve()?;
            let bottle = bottle::load(&paths, &args.bottle)?;
            let dest = run::import_folder(&bottle, &args.folder)?;
            println!("copied game folder into bottle:");
            println!("  {}", dest.display());
            println!(
                "register it: wgh profile add <name> --bottle {} --exe \"{}/<game>.exe\"",
                args.bottle,
                dest.display()
            );
            Ok(ExitCode::SUCCESS)
        }

        Command::Steam { action } => dispatch_steam(action),

        Command::Profile { action } => dispatch_profile(action),

        Command::Setup { action } => dispatch_setup(action),

        Command::Recipe { action } => dispatch_recipe(action),
    }
}

fn dispatch_bottle(action: BottleAction) -> Result<ExitCode> {
    let paths = Paths::resolve()?;
    match action {
        BottleAction::Create {
            name,
            runner,
            runner_path,
            backend,
            sync,
        } => {
            paths.ensure()?;
            let runner = to_runner(runner, runner_path)?;
            let backend = to_backend(&backend);
            let sync = to_sync(&sync);
            if backend.requires_gptk() && !runner.is_gptk() {
                eprintln!(
                    "warning: backend 'd3dmetal' needs a GPTK runner; pass --runner gptk --runner-path <dir>"
                );
            }
            let bottle = bottle::create(&paths, &name, runner, backend, sync)?;
            println!(
                "created bottle '{}' at {}",
                bottle.name,
                bottle.root.display()
            );
            println!("prefix: {}", bottle.prefix().display());
            Ok(ExitCode::SUCCESS)
        }
        BottleAction::List => {
            let bottles = bottle::list(&paths)?;
            if bottles.is_empty() {
                println!("no bottles yet — create one with `wgh bottle create <name>`");
            } else {
                for bottle in bottles {
                    println!(
                        "{:<20} runner={:<12} backend={}",
                        bottle.name,
                        bottle.meta.runner.label(),
                        bottle.meta.backend.label()
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        BottleAction::Remove { name } => {
            bottle::remove(&paths, &name)?;
            println!("removed bottle '{}'", name);
            Ok(ExitCode::SUCCESS)
        }
        BottleAction::Init { name } => {
            let bottle = bottle::load(&paths, &name)?;
            println!("initializing prefix for '{}' (running wineboot)…", name);
            let status = prepare::init_prefix(&bottle, &bottle.meta.runner)?;
            report_status("wineboot", &status);
            Ok(exit_code_from(&status))
        }
        BottleAction::InstallDxvk { name, from } => {
            let bottle = bottle::load(&paths, &name)?;
            let copied = prepare::install_dxvk_from(&bottle, &from)?;
            println!("installed DXVK DLLs into '{}': {}", name, copied.join(", "));
            Ok(ExitCode::SUCCESS)
        }
        BottleAction::InstallDxmt { name, from } => {
            let bottle = bottle::load(&paths, &name)?;
            let copied = prepare::install_dxmt_from(&bottle, &from)?;
            println!("installed DXMT DLLs into '{}': {}", name, copied.join(", "));
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn dispatch_steam(action: SteamAction) -> Result<ExitCode> {
    let paths = Paths::resolve()?;
    paths.ensure()?;
    match action {
        SteamAction::Install {
            bottle: name,
            setup,
        } => {
            let bottle = bottle::load(&paths, &name)?;
            let opts = RunOptions {
                log_file: Some(paths.logs_dir.join(format!("{}-steam-install.log", name))),
                ..Default::default()
            };
            let status = run::run_exe(
                &bottle,
                &bottle.meta.runner,
                &bottle.meta.backend,
                &setup,
                &opts,
            )?;
            report_status("steam installer", &status);
            Ok(exit_code_from(&status))
        }
        SteamAction::Launch {
            bottle: name,
            hud,
            gpu_limit,
        } => {
            let bottle = bottle::load(&paths, &name)?;
            let exe = run::steam_exe_path(&bottle);
            let opts = RunOptions {
                metal_hud: hud,
                gpu_limit_mb: gpu_limit,
                log_file: Some(paths.logs_dir.join(format!("{}-steam.log", name))),
                ..Default::default()
            };
            let status = run::run_exe(
                &bottle,
                &bottle.meta.runner,
                &bottle.meta.backend,
                &exe,
                &opts,
            )?;
            report_status("steam", &status);
            Ok(exit_code_from(&status))
        }
    }
}

fn dispatch_profile(action: ProfileAction) -> Result<ExitCode> {
    let paths = Paths::resolve()?;
    match action {
        ProfileAction::Add {
            name,
            bottle: bottle_name,
            exe,
            backend,
            hud,
            gpu_limit,
            sync,
            env,
            args,
        } => {
            paths.ensure()?;
            bottle::load(&paths, &bottle_name)?;
            let mut profile = GameProfile::new(name.clone(), bottle_name, exe);
            profile.args = args;
            profile.metal_hud = hud;
            profile.gpu_limit_mb = gpu_limit;
            profile.sync = sync.map(|s| to_sync(&s));
            profile.backend = backend.map(|b| to_backend(&b));
            for (key, value) in env {
                profile.env.insert(key, value);
            }
            profile::save(&paths, &profile)?;
            println!("saved profile '{}'", name);
            Ok(ExitCode::SUCCESS)
        }
        ProfileAction::List => {
            let profiles = profile::list(&paths)?;
            if profiles.is_empty() {
                println!("no profiles yet");
            } else {
                for profile in profiles {
                    println!(
                        "{:<20} bottle={:<16} exe={}",
                        profile.name,
                        profile.bottle,
                        profile.exe.display()
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        ProfileAction::Run { name } => {
            paths.ensure()?;
            let profile = profile::load(&paths, &name)?;
            let bottle = bottle::load(&paths, &profile.bottle)?;
            let runner = profile
                .runner
                .clone()
                .unwrap_or_else(|| bottle.meta.runner.clone());
            let backend = profile.backend.unwrap_or(bottle.meta.backend);
            let sync = profile.sync.unwrap_or(bottle.meta.sync);
            let opts = RunOptions {
                args: profile.args.clone(),
                extra_env: profile.env.clone(),
                working_dir: profile.working_dir.clone(),
                metal_hud: profile.metal_hud,
                gpu_limit_mb: profile.gpu_limit_mb,
                sync,
                log_file: Some(paths.logs_dir.join(format!("profile-{}.log", name))),
            };
            let status = run::run_exe(&bottle, &runner, &backend, &profile.exe, &opts)?;
            report_status(&name, &status);
            Ok(exit_code_from(&status))
        }
        ProfileAction::Remove { name } => {
            profile::remove(&paths, &name)?;
            println!("removed profile '{}'", name);
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn dispatch_recipe(action: RecipeAction) -> Result<ExitCode> {
    let paths = Paths::resolve()?;
    match action {
        RecipeAction::List => {
            let names = recipe::list(&paths)?;
            if names.is_empty() {
                println!("no recipes available");
            } else {
                for name in names {
                    let kind = if recipe::load_builtin(&name).is_some() {
                        "builtin"
                    } else {
                        "user"
                    };
                    println!("{:<20} [{}]", name, kind);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        RecipeAction::Show { name } => {
            let recipe = recipe::load(&paths, &name)?;
            print!("{}", recipe::to_toml(&recipe)?);
            Ok(ExitCode::SUCCESS)
        }
        RecipeAction::Apply {
            bottle: bottle_name,
            name,
        } => {
            paths.ensure()?;
            let bottle = bottle::load(&paths, &bottle_name)?;
            let recipe = recipe::load(&paths, &name)?;
            println!("applying recipe '{}' to bottle '{}'…", name, bottle_name);
            let applied = recipe::apply(&bottle, &bottle.meta.runner, &recipe)?;
            for step in &applied {
                println!("  - {}", step);
            }
            println!("recipe '{}' applied ({} steps)", name, applied.len());
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn dispatch_setup(action: SetupAction) -> Result<ExitCode> {
    let paths = Paths::resolve()?;
    match action {
        SetupAction::Wine { cask } => {
            println!("installing Wine via Homebrew (cask: {})…", cask);
            let status = wgh_setup::install_wine_brew(&cask)?;
            report_status("brew", &status);
            Ok(exit_code_from(&status))
        }
        SetupAction::Dxvk {
            bottle: name,
            tag,
            sha256,
        } => {
            let bottle = bottle::load(&paths, &name)?;
            println!("downloading + installing DXVK into '{}'…", name);
            let copied = wgh_setup::install_dxvk_opts(&bottle, tag.as_deref(), sha256.as_deref())?;
            println!("DXVK installed: {}", copied.join(", "));
            Ok(ExitCode::SUCCESS)
        }
        SetupAction::Dxmt {
            bottle: name,
            tag,
            sha256,
        } => {
            let bottle = bottle::load(&paths, &name)?;
            println!("downloading + installing DXMT into '{}'…", name);
            let copied = wgh_setup::install_dxmt_opts(&bottle, tag.as_deref(), sha256.as_deref())?;
            println!("DXMT installed: {}", copied.join(", "));
            Ok(ExitCode::SUCCESS)
        }
        SetupAction::All {
            bottle: name,
            cask,
            dxvk_tag,
            dxvk_sha256,
            dxmt_tag,
            dxmt_sha256,
        } => {
            println!("installing Wine via Homebrew (cask: {})…", cask);
            let status = wgh_setup::install_wine_brew(&cask)?;
            if !status.success() {
                report_status("brew", &status);
                return Ok(exit_code_from(&status));
            }
            let bottle = bottle::load(&paths, &name)?;
            let dxvk =
                wgh_setup::install_dxvk_opts(&bottle, dxvk_tag.as_deref(), dxvk_sha256.as_deref())?;
            println!("DXVK installed: {}", dxvk.join(", "));
            let dxmt =
                wgh_setup::install_dxmt_opts(&bottle, dxmt_tag.as_deref(), dxmt_sha256.as_deref())?;
            println!("DXMT installed: {}", dxmt.join(", "));
            Ok(ExitCode::SUCCESS)
        }
    }
}
