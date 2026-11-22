//! Where this shell's files go; until [`install`] runs, every answer here lies under a scratch root private to the process, so a test, a preview or a benchmark never reads or writes the user's files.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use telar::{AppPathsProvider, paths};

/// The name every app-scoped directory is nested under, and the one handed to the runner.
pub const APP: &str = "hogar-shell";

static INSTALLED: OnceLock<()> = OnceLock::new();
static ISOLATED: OnceLock<PathBuf> = OnceLock::new();

/// Points every directory here at the user's own, and declares them to Telar.
pub fn install() {
    let _ = INSTALLED.set(());
    paths::install(APP, Arc::new(ShellPaths));
}

fn installed() -> bool {
    INSTALLED.get().is_some()
}

/// The scratch root this process resolves under, or `None` once [`install`] has pointed it at the user's directories; never removed at exit since producer threads may still be writing then, so each process clears the roots of processes that are gone instead.
pub fn isolated_root() -> Option<PathBuf> {
    (!installed()).then(|| {
        ISOLATED
            .get_or_init(|| {
                let parent = isolated_parent();
                remove_stale_roots(&parent);
                parent.join(std::process::id().to_string())
            })
            .clone()
    })
}

fn isolated_parent() -> PathBuf {
    std::env::temp_dir().join(format!("{APP}-isolated"))
}

/// Removes every root under `parent` whose process has exited. A pid still running — this one, or one the kernel has reused — keeps its root.
fn remove_stale_roots(parent: &Path) {
    let Ok(entries) = parent.read_dir() else {
        return;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if !Path::new("/proc").join(pid.to_string()).exists() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// The directories this shell declares to Telar, so `telar::paths::*` and every widget behind it resolve the same places the shell writes to.
pub struct ShellPaths;

impl AppPathsProvider for ShellPaths {
    fn config_dir(&self) -> Option<PathBuf> {
        Some(xdg_config_home())
    }

    fn data_dir(&self) -> Option<PathBuf> {
        Some(xdg_data_home())
    }

    fn cache_dir(&self) -> Option<PathBuf> {
        Some(xdg("XDG_CACHE_HOME", ".cache"))
    }

    fn state_dir(&self) -> Option<PathBuf> {
        Some(xdg("XDG_STATE_HOME", ".local/state"))
    }

    /// `$XDG_RUNTIME_DIR` when the session provides one (tmpfs, cleaned on logout — where a socket belongs), else a `/tmp` path scoped to the user so two users on one machine never collide.
    fn runtime_dir(&self) -> Option<PathBuf> {
        if let Some(root) = isolated_root() {
            return Some(root.join("runtime"));
        }
        Some(
            std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| {
                    let uid = std::env::var("UID").unwrap_or_else(|_| "user".to_string());
                    PathBuf::from(format!("/tmp/hogar-shell-{uid}"))
                }),
        )
    }
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match isolated_root() {
        Some(root) => root.join("home").join(fallback),
        None => resolve_base(std::env::var_os(var), std::env::var_os("HOME"), fallback),
    }
}

/// The XDG rule over values rather than the environment: the variable when it names a non-empty path, else `home` joined with `fallback`, else `fallback` relative.
fn resolve_base(var: Option<OsString>, home: Option<OsString>, fallback: &str) -> PathBuf {
    var.map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| home.map(|h| PathBuf::from(h).join(fallback)))
        .unwrap_or_else(|| PathBuf::from(fallback))
}

/// Creates `dir` (and its parents) and returns it, so a caller can chain straight into a file path.
pub fn ensure_dir(dir: PathBuf) -> PathBuf {
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::warn!("could not create {}: {e}", dir.display());
    }
    dir
}

/// The user's home directory, or `None` where `$HOME` names nothing.
pub fn home_dir() -> Option<PathBuf> {
    match isolated_root() {
        Some(root) => Some(root.join("home")),
        None => paths::home(),
    }
}

/// Expands a leading `~` (bare or `~/…`) to the home directory, leaving every other path untouched.
pub fn expand_tilde(path: &Path) -> PathBuf {
    match (path.strip_prefix("~"), home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_path_buf(),
    }
}

/// A well-known user directory (`XDG_PICTURES_DIR`, `XDG_VIDEOS_DIR`, …), else `<home>/<fallback>`.
///
/// Sessions rarely export these: `xdg-user-dirs` writes them to `user-dirs.dirs` for a login script to source, so reading that file is what finds a localized directory such as `Imágenes`.
pub fn user_dir(name: &str, fallback: &str) -> PathBuf {
    let Some(home) = home_dir() else {
        return PathBuf::from(fallback);
    };
    if isolated_root().is_some() {
        return home.join(fallback);
    }
    if let Some(value) = std::env::var_os(name).filter(|v| !v.is_empty()) {
        return PathBuf::from(value);
    }
    std::fs::read_to_string(xdg_config_home().join("user-dirs.dirs"))
        .ok()
        .and_then(|text| parse_user_dirs(&text, name))
        .map(|value| PathBuf::from(value.replace("$HOME", &home.to_string_lossy())))
        .unwrap_or_else(|| home.join(fallback))
}

/// Reads one `NAME="value"` assignment out of `user-dirs.dirs`, leaving `$HOME` in the value for the caller to expand.
fn parse_user_dirs(text: &str, name: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim().trim_matches('"').to_string())
        .filter(|value| !value.is_empty())
}

/// The base every desktop reads user configuration from — `$XDG_CONFIG_HOME` — for what other programs put there, such as the GTK icon theme.
pub fn xdg_config_home() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

/// The base every desktop reads user data from — `$XDG_DATA_HOME` — for what other programs put there, such as icon themes and `.desktop` files.
pub fn xdg_data_home() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share")
}

/// The bases every desktop reads shared data from — `$XDG_DATA_DIRS`, else the spec's `/usr/local/share` and `/usr/share` — for installed applications, icon themes and pixmaps. None while isolated, so a test or a preview sees only what its scratch home holds rather than the machine's software.
pub fn xdg_data_dirs() -> Vec<PathBuf> {
    if isolated_root().is_some() {
        return Vec::new();
    }
    let dirs = std::env::var_os("XDG_DATA_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    std::env::split_paths(&dirs)
        .filter(|dir| !dir.as_os_str().is_empty())
        .collect()
}

/// The config the user owns and edits.
pub fn config_dir() -> PathBuf {
    xdg_config_home().join(APP)
}

/// Persistent user state — notes and notification history.
pub fn data_dir() -> PathBuf {
    xdg_data_home().join(APP)
}

/// Machine-written state the user never edits: what the shell remembers across restarts, as opposed to the config they own.
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join(APP)
}

/// Regenerable artifacts — icons, cover art, thumbnails — that are safe to delete.
pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache").join(APP)
}

/// Where the IPC socket lives.
pub fn runtime_dir() -> PathBuf {
    ShellPaths
        .runtime_dir()
        .map(|base| base.join(APP))
        .unwrap_or_else(|| PathBuf::from("/tmp").join(APP))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every app directory is nested under the shell's own name, so two programs sharing a base never share a file.
    #[test]
    fn every_app_directory_is_scoped_to_the_shell() {
        for dir in [
            config_dir(),
            data_dir(),
            state_dir(),
            cache_dir(),
            runtime_dir(),
        ] {
            assert!(
                dir.ends_with(APP),
                "{} is not scoped to {APP}",
                dir.display()
            );
        }
    }

    #[test]
    fn the_runtime_directory_is_absolute() {
        let dir = ShellPaths.runtime_dir().expect("always answers");
        assert!(
            dir.is_absolute(),
            "a socket needs an absolute path: {}",
            dir.display()
        );
    }

    /// A test binary never installs, so everything it can be told about the user's directories has to land in its own scratch tree.
    #[test]
    fn a_process_that_never_installed_resolves_nothing_outside_its_scratch_root() {
        let root = isolated_root().expect("only the binary installs");
        assert!(root.starts_with(std::env::temp_dir()));
        let resolved = [
            config_dir(),
            data_dir(),
            state_dir(),
            cache_dir(),
            runtime_dir(),
            xdg_config_home(),
            xdg_data_home(),
            home_dir().expect("the scratch tree has a home"),
            expand_tilde(Path::new("~/.face")),
            expand_tilde(Path::new("~")),
            user_dir("XDG_PICTURES_DIR", "Pictures"),
            user_dir("XDG_VIDEOS_DIR", "Videos"),
        ];
        for path in resolved {
            assert!(
                path.starts_with(&root),
                "{} is outside {}",
                path.display(),
                root.display()
            );
        }
        assert_eq!(expand_tilde(Path::new("/etc/x")), Path::new("/etc/x"));
    }

    #[test]
    fn a_user_directory_is_read_from_its_assignment_and_comments_are_skipped() {
        let text = "# XDG_PICTURES_DIR=\"$HOME/Old\"\nXDG_VIDEOS_DIR=\"$HOME/Vídeos\"\n XDG_PICTURES_DIR = \"$HOME/Imágenes\"\nXDG_MUSIC_DIR=\"\"\n";
        assert_eq!(
            parse_user_dirs(text, "XDG_PICTURES_DIR").as_deref(),
            Some("$HOME/Imágenes")
        );
        assert_eq!(parse_user_dirs(text, "XDG_MUSIC_DIR"), None);
        assert_eq!(parse_user_dirs(text, "XDG_DESKTOP_DIR"), None);
    }

    #[test]
    fn an_empty_variable_falls_back_to_home_then_to_a_relative_path() {
        assert_eq!(
            resolve_base(Some("/x".into()), Some("/h".into()), ".cache"),
            Path::new("/x")
        );
        assert_eq!(
            resolve_base(Some("".into()), Some("/h".into()), ".cache"),
            Path::new("/h/.cache")
        );
        assert_eq!(resolve_base(None, None, ".cache"), Path::new(".cache"));
    }

    /// A scratch root outlives its process, so the next process clears the ones whose process is gone — and only those.
    #[test]
    fn only_the_roots_of_exited_processes_are_cleared() {
        let parent = isolated_root()
            .expect("only the binary installs")
            .join("stale-roots");
        let exited = parent.join(u32::MAX.to_string());
        let running = parent.join(std::process::id().to_string());
        let foreign = parent.join("not-a-pid");
        for root in [&exited, &running, &foreign] {
            std::fs::create_dir_all(root.join("home")).expect("a root to clear");
        }
        remove_stale_roots(&parent);
        assert!(!exited.exists(), "a root nothing runs under is left behind");
        assert!(running.exists(), "a running process lost its root");
        assert!(foreign.exists(), "a directory that is no root was removed");
        let _ = std::fs::remove_dir_all(&parent);
    }

    /// The scratch root only holds if nothing works the user's directories out for itself, so the environment variables that name them are read here and nowhere else.
    #[test]
    fn only_this_module_reads_where_the_users_directories_are() {
        for needle in [
            "\"HOME\"",
            "\"XDG_CONFIG_HOME\"",
            "\"XDG_DATA_HOME\"",
            "\"XDG_DATA_DIRS\"",
            "\"XDG_STATE_HOME\"",
            "\"XDG_CACHE_HOME\"",
            "telar::paths",
            "services_core::app_paths",
        ] {
            let offenders = crate::deps::tests::sources_containing(needle, &["util/src/paths.rs"]);
            assert!(
                offenders.is_empty(),
                "these resolve a user directory without `util::paths` (`{needle}`): {offenders:#?}"
            );
        }
    }
}
