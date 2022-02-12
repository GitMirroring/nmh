// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

pub mod base64;
pub mod client;
pub mod folder;
pub mod hacks;
pub mod lock;
pub mod message;
pub mod netsec;
pub mod profile;
pub mod str;

mod error;
pub use error::Error;

pub use netsec::netsec::Netsec;
pub use profile::p::Profile;

/// on error, nmh_init writes to stderr and this panics
pub fn init(argv0: std::ffi::CString) -> Context {
    let csptr = argv0.as_ptr();
    // The only caller (imap-folder-manager) always wants the context.
    let read_context = true;
    // And also doesn't need to check version because it already happened.
    let check_version = false;
    if unsafe { sbr::nmh_init(csptr, read_context as i32, check_version as i32) } < 0 {
        // nmh_init already spewed to stderr
        panic!("nmh_init")
    }
    Context { _argv0: argv0 }
}

// Conceptually, things like netsec depend on this.  But it's currently all
// globals and you just have to call things in the right magical order or things
// break.  We use this to at least enforce things in Rust.
pub struct Context {
    _argv0: std::ffi::CString,
}

impl Context {
    pub fn profile(&self) -> Profile {
        Profile(self)
    }
}

pub(crate) mod sbr;

/// Return a reasonably-human-readable description of the current time.
/// # Safety
/// As safe as `dtimenow`.
pub unsafe fn dtimenow() -> &'static std::ffi::CStr {
    std::ffi::CStr::from_ptr(sbr::dtimenow(0))
}

type Result<T> = std::result::Result<T, Error>;
