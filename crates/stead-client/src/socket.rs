//! Where the local Steady's Unix socket is.

use std::ffi::OsString;
use std::path::PathBuf;

/// The socket's file name, in whichever directory holds it.
const SOCKET_NAME: &str = "steady.sock";

/// The local Steady's Unix socket, from this process's environment and user.
///
/// See [`local_socket_path_from`] for the rules.
pub fn local_socket_path() -> PathBuf {
    local_socket_path_from(|name| std::env::var_os(name), current_uid())
}

/// The local Steady's Unix socket, for the environment `var` reads and the user `uid`:
///
/// 1. `$STEAD_HOME/steady.sock`, when `STEAD_HOME` is set;
/// 2. otherwise `$XDG_RUNTIME_DIR/stead/steady.sock`, when `XDG_RUNTIME_DIR` is set;
/// 3. otherwise `${TMPDIR:-/tmp}/stead-<uid>/steady.sock`.
///
/// A variable that is set but empty counts as unset.
pub fn local_socket_path_from(var: impl Fn(&str) -> Option<OsString>, uid: u32) -> PathBuf {
    let var = |name| {
        var(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(stead_home) = var("STEAD_HOME") {
        return stead_home.join(SOCKET_NAME);
    }
    if let Some(runtime_dir) = var("XDG_RUNTIME_DIR") {
        return runtime_dir.join("stead").join(SOCKET_NAME);
    }
    var("TMPDIR")
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(format!("stead-{uid}"))
        .join(SOCKET_NAME)
}

unsafe extern "C" {
    /// POSIX `getuid`, which always succeeds. `uid_t` is a u32 on every target Stead
    /// builds for.
    safe fn getuid() -> u32;
}

/// This process's real user id.
fn current_uid() -> u32 {
    getuid()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn path(vars: &[(&str, &str)], uid: u32) -> PathBuf {
        let vars: HashMap<String, OsString> = vars
            .iter()
            .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
            .collect();
        local_socket_path_from(|name| vars.get(name).cloned(), uid)
    }

    #[test]
    fn it_is_under_the_runtime_dir() {
        assert_eq!(
            path(
                &[
                    ("XDG_RUNTIME_DIR", "/run/user/1000"),
                    ("TMPDIR", "/var/tmp")
                ],
                1000
            ),
            PathBuf::from("/run/user/1000/stead/steady.sock")
        );
    }

    #[test]
    fn without_a_runtime_dir_it_is_in_a_per_user_dir_under_tmpdir() {
        assert_eq!(
            path(&[("TMPDIR", "/var/folders/xy/T/")], 501),
            PathBuf::from("/var/folders/xy/T/stead-501/steady.sock")
        );
    }

    #[test]
    fn without_tmpdir_it_is_under_tmp() {
        assert_eq!(
            path(&[], 1000),
            PathBuf::from("/tmp/stead-1000/steady.sock")
        );
    }

    #[test]
    fn stead_home_overrides_both() {
        assert_eq!(
            path(
                &[
                    ("STEAD_HOME", "/home/me/.stead-dev"),
                    ("XDG_RUNTIME_DIR", "/run/user/1000"),
                    ("TMPDIR", "/var/tmp"),
                ],
                1000
            ),
            PathBuf::from("/home/me/.stead-dev/steady.sock")
        );
    }

    #[test]
    fn an_empty_variable_counts_as_unset() {
        assert_eq!(
            path(
                &[("STEAD_HOME", ""), ("XDG_RUNTIME_DIR", ""), ("TMPDIR", "")],
                7
            ),
            PathBuf::from("/tmp/stead-7/steady.sock")
        );
    }

    #[test]
    fn the_real_environment_resolves_to_a_steady_sock() {
        assert!(local_socket_path().ends_with("steady.sock"));
    }
}
