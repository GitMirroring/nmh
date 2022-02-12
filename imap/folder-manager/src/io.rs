//! I/O routines (currently just [redirect_to]
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::os::unix::ffi::OsStrExt;
use std::os::unix::io::RawFd;

/// Close `clobber` and reopen it as `path`.
pub fn redirect_to(clobber: RawFd, path: &std::path::Path) -> Result<(), String> {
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
    if unsafe { libc::dup2(fd, clobber) } < 0 {
        return Err(format!(
            "dup2({}, {}):  {}",
            path.display(),
            clobber,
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
