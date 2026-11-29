//! Launches typst, zathura, editors, terminals and file managers.

use crate::config::{Config, split_command};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct Runner {
    inner: Arc<RunnerInner>,
}

struct RunnerInner {
    cfg: Config,
    root: PathBuf,
    cache_dir: PathBuf,
    watcher: Mutex<Option<Watcher>>,
    prepare_lock: Mutex<()>,
}

struct Watcher {
    child: Child,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Prepared {
    pub key: String,
    pub entry: String,
    pub pdf: String,
}

impl Runner {
    pub fn new(cfg: Config, root: &Path) -> Self {
        let cache_dir = if Path::new(&cfg.cache_dir).is_absolute() {
            PathBuf::from(&cfg.cache_dir)
        } else {
            root.join(&cfg.cache_dir)
        };
        Self {
            inner: Arc::new(RunnerInner {
                cfg,
                root: root.to_path_buf(),
                cache_dir: cache_dir.join("entries"),
                watcher: Mutex::new(None),
                prepare_lock: Mutex::new(()),
            }),
        }
    }

    /// Write, compile and open a Typst entry, then keep a single watch process
    /// alive for the most recently opened document.
    pub fn prepare(
        &self,
        key: &str,
        source: &str,
        entry_name: &str,
        pdf_name: &str,
    ) -> Result<Prepared, String> {
        let _guard = self
            .inner
            .prepare_lock
            .lock()
            .map_err(|_| "runner lock poisoned".to_string())?;

        let directory = self.cache_path(key);
        fs::create_dir_all(&directory)
            .map_err(|error| format!("cache {}: {error}", directory.display()))?;

        let entry_name = if entry_name.is_empty() {
            "entry.typ"
        } else {
            entry_name
        };
        let entry = directory.join(entry_name);
        let pdf = directory.join(pdf_name);
        fs::write(&entry, source)
            .map_err(|error| format!("scrivo {}: {error}", entry.display()))?;

        self.compile(&entry, &pdf)?;
        self.open_zathura(&pdf)?;
        self.stop_watcher();
        self.start_watcher(&entry, &pdf, &directory)?;

        Ok(Prepared {
            key: key.to_string(),
            entry: entry.display().to_string(),
            pdf: pdf.display().to_string(),
        })
    }

    fn compile(&self, entry: &Path, pdf: &Path) -> Result<(), String> {
        let mut parts = split_command(&self.inner.cfg.typst);
        if parts.is_empty() {
            parts.push("typst".to_string());
        }
        let output = Command::new(&parts[0])
            .args(&parts[1..])
            .arg("compile")
            .arg("--root")
            .arg(&self.inner.root)
            .arg(entry)
            .arg(pdf)
            .current_dir(&self.inner.root)
            .output()
            .map_err(|error| format!("typst compile: {error}"))?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr);
            return Err(format!("typst compile: {}", message.trim()));
        }
        Ok(())
    }

    fn start_watcher(&self, entry: &Path, pdf: &Path, directory: &Path) -> Result<(), String> {
        let log = File::create(directory.join("typst-watch.log"))
            .map_err(|error| format!("log typst: {error}"))?;
        let log_err = log
            .try_clone()
            .map_err(|error| format!("log typst: {error}"))?;

        let mut parts = split_command(&self.inner.cfg.typst);
        if parts.is_empty() {
            parts.push("typst".to_string());
        }
        let mut command = Command::new(&parts[0]);
        command
            .args(&parts[1..])
            .arg("watch")
            .arg("--root")
            .arg(&self.inner.root)
            .arg(entry)
            .arg(pdf)
            .current_dir(&self.inner.root)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(log_err));
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }

        let child = command
            .spawn()
            .map_err(|error| format!("typst watch: {error}"))?;
        if let Ok(mut watcher) = self.inner.watcher.lock() {
            *watcher = Some(Watcher { child });
        }
        Ok(())
    }

    fn stop_watcher(&self) {
        let Ok(mut guard) = self.inner.watcher.lock() else {
            return;
        };
        let Some(mut watcher) = guard.take() else {
            return;
        };
        let pid = watcher.child.id() as i32;
        #[cfg(unix)]
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match watcher.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(25));
                }
                _ => {
                    #[cfg(unix)]
                    unsafe {
                        libc::kill(-pid, libc::SIGKILL);
                    }
                    let _ = watcher.child.wait();
                    break;
                }
            }
        }
    }

    pub fn open_zathura(&self, pdf: &Path) -> Result<(), String> {
        let parts = split_command(&self.inner.cfg.zathura);
        if parts.is_empty() {
            return Err("zathura: comando vuoto".to_string());
        }
        let mut command = Command::new(&parts[0]);
        command
            .args(&parts[1..])
            .arg(pdf)
            .current_dir(&self.inner.root);
        detach(command)
    }

    /// Open a file in the configured editor. Terminal editors are wrapped in a
    /// new terminal window because a GUI app cannot hand over its own tty.
    /// Like [`Self::open_editor`], but waits for the editor process to exit.
    /// Used to refresh the snapshot after an edit, matching the TUI behaviour.
    pub fn open_editor_and_wait(&self, path: &Path) -> Result<(), String> {
        let mut command = self.editor_command(path)?;
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|error| io_error_message(&error))?;
        let status = child.wait().map_err(|error| error.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("editor terminato con {status}"))
        }
    }

    fn editor_command(&self, path: &Path) -> Result<Command, String> {
        let editor = split_command(&self.inner.cfg.editor);
        let Some(program) = editor.first() else {
            return Err("editor: comando vuoto".to_string());
        };
        let needs_terminal = matches!(
            Path::new(program)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(program),
            "nvim" | "vim" | "vi" | "nano" | "hx" | "helix" | "micro" | "emacs"
        );

        if needs_terminal {
            if let Some(parts) = self.terminal_parts() {
                let mut command = terminal_command(&parts, &editor, path);
                command.current_dir(&self.inner.root);
                return Ok(command);
            }
            return Err(format!(
                "serve un terminale per {program}: imposta terminal.command nella config"
            ));
        }

        let mut command = Command::new(program);
        command
            .args(&editor[1..])
            .arg(path)
            .current_dir(&self.inner.root);
        Ok(command)
    }

    /// Open a new terminal window rooted at `directory`.
    pub fn open_shell(&self, directory: &Path) -> Result<(), String> {
        let Some(parts) = self.terminal_parts() else {
            return Err(
                "terminale non configurato: imposta terminal.command nella config".to_string(),
            );
        };
        let mut command = Command::new(&parts[0]);
        command
            .args(&parts[1..])
            .current_dir(directory)
            .env("DIDATTICA_UI", "1");
        if matches!(
            Path::new(&parts[0])
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(""),
            "gnome-terminal" | "kgx"
        ) {
            command.arg("--");
        }
        if let Some(shell) = split_command(&self.inner.cfg.shell).first() {
            command.arg(shell);
        }
        detach(command)
    }

    pub fn open_explorer(&self, directory: &Path) -> Result<(), String> {
        let parts = split_command(&self.inner.cfg.explorer);
        let Some(program) = parts.first() else {
            return Err("explorer: comando vuoto".to_string());
        };
        let mut command = Command::new(program);
        command
            .args(&parts[1..])
            .arg(directory)
            .current_dir(directory);
        detach(command)
    }

    fn terminal_parts(&self) -> Option<Vec<String>> {
        let configured = split_command(&self.inner.cfg.terminal.command);
        if !configured.is_empty() {
            return Some(configured);
        }
        for candidate in [
            "alacritty",
            "kitty",
            "foot",
            "wezterm",
            "gnome-terminal",
            "konsole",
            "xterm",
        ] {
            if which(candidate) {
                return Some(vec![candidate.to_string()]);
            }
        }
        None
    }

    fn cache_path(&self, key: &str) -> PathBuf {
        let mut path = self.inner.cache_dir.clone();
        for part in key.split('/') {
            path.push(safe_segment(part));
        }
        path
    }
}

fn safe_segment(value: &str) -> String {
    let value = value.replace(['/', '\\'], "_");
    if value.is_empty() || value == "." || value == ".." {
        "_".to_string()
    } else {
        value
    }
}

fn terminal_command(parts: &[String], editor: &[String], path: &Path) -> Command {
    let program = Path::new(&parts[0])
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let mut command = Command::new(&parts[0]);
    command.args(&parts[1..]);
    match program {
        "gnome-terminal" | "kgx" => {
            command.arg("--");
        }
        "konsole" | "xterm" | "st" | "alacritty" => {
            command.arg("-e");
        }
        "wezterm" => {
            command.arg("start").arg("--");
        }
        _ => {}
    }
    command.args(editor).arg(path);
    command
}

fn which(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|directory| directory.join(program).is_file())
    })
}

fn detach(mut command: Command) -> Result<(), String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|error| io_error_message(&error))?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn io_error_message(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => format!("comando non trovato: {error}"),
        _ => error.to_string(),
    }
}

impl Drop for RunnerInner {
    fn drop(&mut self) {
        if let Ok(watcher) = self.watcher.get_mut()
            && let Some(mut watcher) = watcher.take()
        {
            let pid = watcher.child.id() as i32;
            #[cfg(unix)]
            unsafe {
                libc::kill(-pid, libc::SIGTERM);
            }
            let _ = watcher.child.wait();
        }
    }
}

impl std::fmt::Debug for Runner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runner")
            .field("root", &self.inner.root)
            .finish_non_exhaustive()
    }
}
