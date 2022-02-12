//! lock and unlock files (lock_file.h wrapper)
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::io::FromRawFd as _;
use std::os::unix::io::IntoRawFd as _;

pub struct ReadWrite {
    file: Option<std::fs::File>,
    path: std::ffi::CString,
}

impl ReadWrite {
    pub fn open_or_create<P: AsRef<std::path::Path>>(path: P) -> Result<Self, crate::Error> {
        // Makes a copy of the byte array.  Wasteful, and we do this fairly often, but gut says not
        // a problem.  Don't avoid the copy without profiling.
        let path_cs = std::ffi::CString::new(path.as_ref().as_os_str().as_bytes())?;
        // Check UTF-8 path upfront.
        path_cs.to_str()?;
        let mode = libc::O_RDWR | libc::O_CREAT | libc::O_APPEND;
        let fd: std::os::raw::c_int = unsafe { lkopendata(&path_cs, mode) };
        if fd < 0 {
            Err(crate::Error::describe(
                std::io::Error::last_os_error(),
                format_args!("{}", path.as_ref().display()),
            ))
        } else {
            Ok(Self {
                file: Some(unsafe { std::fs::File::from_raw_fd(fd) }),
                path: path_cs,
            })
        }
    }

    pub fn path_as_str(&self) -> &str {
        self.path.to_str().unwrap_or("non-UTF-8 path?!")
    }

    pub fn sync_all(&mut self) -> Result<(), crate::Error> {
        self.file
            .as_mut()
            .expect("file to be open")
            .sync_all()
            .map_err(|e| crate::Error::describe(e, format_args!("{}", self.path_as_str())))
    }

    pub fn truncate(&mut self, size: u64) -> Result<(), crate::Error> {
        self.file
            .as_mut()
            .expect("file to be open")
            .set_len(size)
            .map_err(|e| crate::Error::describe(e, format_args!("{}", self.path_as_str())))
    }

    pub fn close(mut self) -> Result<(), crate::Error> {
        close(self.file.take().expect("_close called twice"), &self.path)
    }
}

impl Drop for ReadWrite {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            close(file, &self.path).expect("close failed in Drop")
        }
    }
}

impl std::io::Read for ReadWrite {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.as_mut().expect("file to be open").read(buf)
    }
}

impl std::io::Write for ReadWrite {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.file.as_mut().expect("file to be open").write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.as_mut().expect("file to be open").flush()
    }
}

fn close(file: std::fs::File, path: &std::ffi::CStr) -> Result<(), crate::Error> {
    let fd: std::os::raw::c_int = file.into_raw_fd();
    let path_ptr = path.to_bytes_with_nul().as_ptr() as *const std::os::raw::c_char;
    if unsafe { crate::sbr::lkclosedata(fd, path_ptr) } < 0 {
        Err(crate::Error::describe(
            std::io::Error::last_os_error(),
            format_args!("{}", path.to_str().unwrap_or("non-UTF-8 path?!")),
        ))
    } else {
        Ok(())
    }
}

unsafe fn lkopendata(path_cs: &std::ffi::CStr, oflags: std::os::raw::c_int) -> std::os::raw::c_int {
    let path_ptr = path_cs.to_bytes_with_nul().as_ptr() as *const std::os::raw::c_char;
    let mut failed_to_lock: std::os::raw::c_int = 0;
    let failed_to_lock_ptr = &mut failed_to_lock as *mut std::os::raw::c_int;
    crate::sbr::lkopendata(path_ptr, oflags, 0o666, failed_to_lock_ptr)
}
