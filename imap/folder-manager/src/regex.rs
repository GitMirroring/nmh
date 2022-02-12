//! bare-bones `regex.h` wrapper
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::os::raw::{c_char, c_int};

use libc::{regcomp, regex_t, regexec, regfree, regmatch_t, REG_NOMATCH, REG_NOSUB};

/// Simply panics if anything goes wrong.  At some point we should polish this.
#[derive(Debug)]
pub struct Regex(MaybeUninit<regex_t>);

impl Regex {
    pub fn compile(pattern: &CStr) -> Self {
        let mut this = Self(MaybeUninit::uninit());
        let preg: *mut regex_t = this.0.as_mut_ptr();
        let pat_cstr: *const c_char = pattern.as_ptr();
        let cflags: c_int = REG_NOSUB;
        if unsafe { regcomp(preg, pat_cstr, cflags) } != 0 {
            todo!("regcomp error")
        }
        this
    }

    pub fn matches(&self, s: &str) -> bool {
        // Makes a copy of the byte array.  Wasteful, but we only do this once per folder in inc.
        // Don't avoid the copy without profiling.
        let cstring = match std::ffi::CString::new(s) {
            // This only returns error on embedded null byte and it's fair to call that not a match.
            Err(_) => return false,
            Ok(value) => value,
        };
        let preg: *const regex_t = self.0.as_ptr();
        let string: *const c_char = cstring.as_c_str().as_ptr();
        let nmatch = 0;
        let pmatch: *mut regmatch_t = std::ptr::null_mut();
        let eflags = 0;
        match unsafe { regexec(preg, string, nmatch, pmatch, eflags) } {
            0 => true,
            REG_NOMATCH => false,
            _ => todo!("regexec error"),
        }
    }
}

impl Drop for Regex {
    fn drop(&mut self) {
        let preg: *mut regex_t = self.0.as_mut_ptr();
        unsafe { regfree(preg) }
    }
}

#[cfg(test)]
mod tests;
