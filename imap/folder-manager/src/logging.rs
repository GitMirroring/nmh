//! logging routines
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::io::Write as _;
use std::os::unix::ffi::OsStrExt as _;

// TODO make this a macro so we capture the line/file where this is called?
/// Log at `level` parts of `s`.
///
/// First logs all of `s` and then logs only the parts between `start`
/// and `one_past_end`, like so:
///
/// ```text
///  (UID 6 FLAGS (\Seen) BODY[] {91}
///       ' FLAGS (\Seen) BODY[] {91}'
/// ```
pub fn log_string_parts(level: log::Level, s: &str, start: usize, one_past_end: usize) {
    if log::log_enabled!(level) {
        log::log!(level, " {}", s);
        log::log!(
            level,
            "{}'{}{}'",
            std::str::from_utf8(&vec![32; start]).expect("32 (SPC) is valid UTF-8"),
            &s[start..one_past_end],
            std::str::from_utf8(&vec![32; s.len() - one_past_end])
                .expect("32 (SPC) is valid UTF-8"),
        );
    }
}

/// Log at [log::Level::Error] `e`, and its [std::error::Error::source] if any, and its... and so on.
pub fn error(mut e: &dyn std::error::Error) {
    let mut i = 0;
    log::error!("{}:  {:?}", i, e);
    loop {
        i += 1;
        if let Some(source) = e.source() {
            e = source;
            log::error!("{}:  {:?}", i, e);
        } else {
            break;
        }
    }
}

/// Redirect the standard error (file descriptor 2) to the file named `path`.
pub fn redirect_stderr_to(path: std::path::PathBuf) -> Result<(), String> {
    let fd = {
        let cs = std::ffi::CString::new(path.as_os_str().as_bytes())
            .expect("Path not to contain null byte");
        let cp = cs.as_bytes_with_nul().as_ptr() as *const libc::c_char;
        unsafe { libc::open(cp, libc::O_APPEND | libc::O_CREAT | libc::O_WRONLY, 0o600) }
    };
    if fd < 0 {
        return Err(format!(
            "open({}):  {}",
            path.display(),
            std::io::Error::last_os_error()
        ));
    }
    if unsafe { libc::dup2(fd, 2) } < 0 {
        return Err(format!(
            "dup2({}, stderr):  {}",
            path.display(),
            std::io::Error::last_os_error()
        ));
    }
    if unsafe { libc::close(fd) } < 0 {
        return Err(format!(
            "close({}):  {}",
            path.display(),
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

/// Install a [log::Log] implementation ([Logger]) based on the `mh-profile(5)` and which
/// Panics if it cannot persist logs to configured files.
pub fn install(prefixed: &nmh::profile::Prefixed) -> Result<(), String> {
    let default = prefixed
        .get("log-level")
        .map(|level_s| level_s.parse::<log::LevelFilter>())
        .unwrap_or(Ok(log::LevelFilter::Off))
        .map_err(|e| e.to_string())?;
    let mut max = default;
    let mut module_to_level = std::collections::HashMap::new();
    if let Some(modules) = prefixed.get("log-modules") {
        for module in nmh::hacks::split(modules) {
            if let Some(level_s) = prefixed.get(&format!("log-module-{}", module)) {
                let level = level_s
                    .parse::<log::LevelFilter>()
                    .map_err(|e| e.to_string())?;
                max = std::cmp::max(level, max);
                module_to_level.insert(module.to_owned(), level);
            }
        }
    }

    let mut level_to_path = std::collections::HashMap::new();
    let mut last: Option<std::path::PathBuf> = None;
    for level in &[
        log::Level::Trace,
        log::Level::Debug,
        log::Level::Info,
        log::Level::Warn,
        log::Level::Error,
    ] {
        // TODO need to support relative and absolute in all paths read from profile
        match prefixed.get(&format!("log-{}-to", level)) {
            Some(path_s) => {
                let buf = std::path::Path::new(path_s).to_owned();
                level_to_path.insert(*level, buf.clone());
                last = Some(buf)
            }
            _ => {
                if let Some(path) = &last {
                    level_to_path.insert(*level, path.to_owned());
                }
            }
        }
    }

    if default > log::LevelFilter::Off || !module_to_level.is_empty() {
        if level_to_path.is_empty() {
            return Err("logging requested but no log files specified".to_owned());
        }
        log::set_boxed_logger(Box::new(Logger {
            default,
            module_to_level,
            level_to_path,
            pid: std::process::id(),
        }))
        .map_err(|e| e.to_string())?;
        log::set_max_level(max);
    }

    Ok(())
}

struct Logger {
    default: log::LevelFilter,
    module_to_level: std::collections::HashMap<String, log::LevelFilter>,
    level_to_path: std::collections::HashMap<log::Level, std::path::PathBuf>,
    pid: u32,
}

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= self.default
            || self
                .module_to_level
                .get(m.target())
                .map(|level| m.level() <= *level)
                .unwrap_or(false)
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        if let Some(path) = &self.level_to_path.get(&r.metadata().level()) {
            let mut file: std::fs::File = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            file.write_fmt(format_args!(
                "{} {} {} {}:{} {}\n",
                unsafe { nmh::dtimenow() }.to_str().unwrap(),
                self.pid,
                r.level(),
                r.file().unwrap_or("UNKNOWN"),
                r.line().unwrap_or(0),
                r.args()
            ))
            .unwrap();
            file.sync_all().unwrap()
        }
    }

    fn flush(&self) {}
}
