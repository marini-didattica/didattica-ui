mod app;
mod config;
mod fuzzy;
mod grades;
mod materiale;
mod runner;
mod sort;
mod theme;

use app::DidatticaApp;
use config::Config;
use gpui::{
    App, AppContext as _, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use runner::Runner;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Default)]
struct Args {
    root: Option<String>,
    config: Option<String>,
    print_config: bool,
    check: bool,
    version: bool,
    help: bool,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut args = Self::default();
        let mut values = env::args().skip(1);
        while let Some(value) = values.next() {
            match value.as_str() {
                "--root" => {
                    args.root = Some(values.next().ok_or("--root richiede un valore")?);
                }
                "--config" => {
                    args.config = Some(values.next().ok_or("--config richiede un valore")?);
                }
                "--print-config" => args.print_config = true,
                "--check" => args.check = true,
                "--version" | "-V" => args.version = true,
                "--help" | "-h" => args.help = true,
                other if other.starts_with("--root=") => {
                    args.root = Some(other["--root=".len()..].to_string());
                }
                other if other.starts_with("--config=") => {
                    args.config = Some(other["--config=".len()..].to_string());
                }
                other => return Err(format!("argomento sconosciuto: {other}")),
            }
        }
        Ok(args)
    }

    fn usage() -> &'static str {
        "didattica-ui — a fast, keyboard-first GPUI frontend for materiale\n\n\
         USO:\n  didattica-ui [--root <materiale>] [--config <file>]\n\n\
         OPZIONI:\n  --root <dir>       root del repository materiale (default: cwd, poi ../materiale)\n  --config <file>    file di configurazione\n  --print-config     stampa il path e il contenuto della config, poi esce\n  --check            carica lo snapshot e stampa un riepilogo, poi esce\n  --version          stampa la versione\n  -h, --help         mostra questo aiuto\n"
    }
}

fn main() {
    let args = match Args::parse() {
        Ok(args) => args,
        Err(error) => fatal(error),
    };
    if args.help {
        print!("{}", Args::usage());
        return;
    }
    if args.version {
        println!("didattica-ui {VERSION}");
        return;
    }

    let config_path = match args.config {
        Some(path) => expand_home(&path).unwrap_or_else(|error| fatal(error)),
        None => config::default_path().unwrap_or_else(|error| fatal(error)),
    };
    let config = match config::load(&config_path) {
        Ok(config) => config,
        Err(error) => fatal(error),
    };

    if args.print_config {
        println!("# config: {}", config_path.display());
        match fs::read_to_string(&config_path) {
            Ok(content) => print!("{content}"),
            Err(error) => fatal(format!("config {}: {error}", config_path.display())),
        }
        return;
    }

    let root = match resolve_root(args.root.as_deref()) {
        Ok(root) => root,
        Err(error) => fatal(error),
    };

    if args.check {
        match materiale::load(&root, &config.bun, &config.typst) {
            Ok(state) => {
                println!(
                    "root: {}\ntests: {}\ncohorts: {}\nissues: {}",
                    root.display(),
                    state.tests.len(),
                    state.cohorts.len(),
                    state.issues.len()
                );
                for issue in state.issues {
                    println!("- {issue}");
                }
            }
            Err(error) => fatal(error),
        }
        return;
    }

    run_gui(config, root);
}

fn run_gui(config: Config, root: PathBuf) {
    let runner = Runner::new(config.clone(), &root);
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        let config = config.clone();
        let root = root.clone();
        let runner = runner.clone();
        let handle = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(880.), px(560.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some(format!("didattica-ui · {}", root.display()).into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |_, cx| {
                    let config = config.clone();
                    let root = root.clone();
                    let runner = runner.clone();
                    cx.new(|cx| DidatticaApp::new(config, root, runner, cx))
                },
            )
            .unwrap_or_else(|error| fatal(format!("finestra: {error}")));
        handle
            .update(cx, |app, _window, cx| app.reload(cx))
            .unwrap_or_else(|error| fatal(format!("avvio: {error}")));
        cx.activate(true);
    });
}

fn resolve_root(flag_root: Option<&str>) -> Result<PathBuf, String> {
    if let Some(flag_root) = flag_root {
        let expanded = expand_home(flag_root)?;
        let absolute = absolute_path(&expanded)?;
        materiale::validate_root(&absolute).map_err(|error| error.to_string())?;
        return Ok(absolute);
    }

    let cwd = env::current_dir().map_err(|error| format!("cwd: {error}"))?;
    if materiale::validate_root(&cwd).is_ok() {
        return Ok(cwd);
    }

    let sibling = cwd
        .parent()
        .map(|parent| parent.join("materiale"))
        .unwrap_or_else(|| cwd.join("materiale"));
    if materiale::validate_root(&sibling).is_ok() {
        return Ok(sibling);
    }

    Err("esegui didattica-ui dalla root di materiale oppure passa --root <materiale>".to_string())
}

fn expand_home(value: &str) -> Result<PathBuf, String> {
    if value == "~" {
        return env::var("HOME")
            .map(PathBuf::from)
            .map_err(|error| format!("HOME: {error}"));
    }
    if let Some(rest) = value.strip_prefix("~/") {
        let home = env::var("HOME").map_err(|error| format!("HOME: {error}"))?;
        return Ok(Path::new(&home).join(rest));
    }
    Ok(PathBuf::from(value))
}

fn absolute_path(path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        env::current_dir()
            .map(|cwd| cwd.join(path))
            .map_err(|error| format!("cwd: {error}"))
    }
}

fn fatal(error: impl std::fmt::Display) -> ! {
    eprintln!("didattica-ui: {error}");
    std::process::exit(1);
}
