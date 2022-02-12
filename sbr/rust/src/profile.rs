//! facilities related to [crate::Profile]
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::os::raw::c_char;
use std::path::Path;

use crate::sbr;

pub(crate) mod p {
    use super::*;
    pub struct Profile<'a>(pub(crate) &'a crate::Context);
    impl<'a> Profile<'a> {
        /// Return Some if the profile has a value for `name`, else None.  Panic on any error.
        pub fn get(&self, name: &str) -> Option<&str> {
            get(name)
        }

        /// Return Ok if the profile has a value for `name`, else Err.   Panic on error.
        pub fn get_or_err(&self, name: &str) -> Result<&str, String> {
            get_or_err(name)
        }

        /// Return view into the profile that only exposes components whose names begin with `prefix`.
        pub fn prefixed(&self, prefix: &'a str) -> Prefixed<'a> {
            Prefixed { prefix }
        }

        ////////////////////////////////////////////////////////////////////////////////
        // common parameters
        // See mh-profile(5).

        pub fn path(&self) -> Result<&Path, String> {
            self.get_or_err("path").map(Path::new)
        }

        pub fn previous_sequence(&self) -> Result<&Path, String> {
            self.get_or_err("previous-sequence").map(Path::new)
        }

        pub fn unseen_sequence(&self) -> Result<&Path, String> {
            self.get_or_err("unseen-sequence").map(Path::new)
        }
    }
}

/// Prefixed view of profile; only sees components whose name starts with the prefix.
pub struct Prefixed<'a> {
    prefix: &'a str,
}

impl<'a> Prefixed<'a> {
    /// Prefixed form of [crate::Profile::get].
    pub fn get(&self, name: &str) -> Option<&str> {
        get(&format!("{}{}", self.prefix, name))
    }

    /// Prefixed form of [crate::Profile::get_or_err].
    pub fn get_or_err(&self, name: &str) -> Result<&str, String> {
        get_or_err(&format!("{}{}", self.prefix, name))
    }

    pub fn iter(&self) -> PrefixedIterator<'a> {
        PrefixedIterator {
            prefix: self.prefix,
            np: unsafe { sbr::m_defs },
        }
    }
}

pub struct PrefixedIterator<'a> {
    prefix: &'a str,
    np: *mut sbr::node,
}

impl<'a> Iterator for PrefixedIterator<'a> {
    type Item = (&'a str, &'a std::ffi::CStr);
    fn next(&mut self) -> Option<Self::Item> {
        while !self.np.is_null() {
            let node = self.np;
            self.np = unsafe { (*node).n_next };
            let name_p: *mut c_char = unsafe { (*node).n_name };
            assert!(!name_p.is_null(), "illegal NULL component name");
            let name_cstr = unsafe { std::ffi::CStr::from_ptr(name_p) };
            let name: &str = match name_cstr.to_str() {
                Err(e) => panic!(
                    "{} decoding component name {}",
                    e,
                    name_cstr.to_string_lossy()
                ),
                Ok(value) => value,
            };
            if name.len() < self.prefix.len() {
                continue;
            }
            if !name[..self.prefix.len()].eq_ignore_ascii_case(self.prefix) {
                continue;
            }

            let value_p: *mut c_char = unsafe { (*node).n_field };
            assert!(!value_p.is_null(), "illegal NULL component value");
            let value_cstr = unsafe { std::ffi::CStr::from_ptr(value_p) };
            return Some((&name[self.prefix.len()..], value_cstr));
        }
        None
    }
}

fn get(name: &str) -> Option<&'static str> {
    let mut name_bytes: Vec<u8> = match std::ffi::CString::new(name) {
        Err(_) => return None,
        Ok(value) => value.into_bytes_with_nul(),
    };
    let name_c = name_bytes.as_mut_ptr() as *mut c_char;
    let result: *mut c_char = unsafe { sbr::context_find(name_c) };
    if result.is_null() {
        return None;
    }
    let result_c = unsafe { std::ffi::CStr::from_ptr(result) };
    match result_c.to_str() {
        Err(e) => panic!("{} decoding {}", e, result_c.to_string_lossy()),
        Ok(value) => Some(value),
    }
}

fn get_or_err(name: &str) -> Result<&'static str, String> {
    get(name).ok_or_else(|| format!("required component {} absent from profile", name))
}
