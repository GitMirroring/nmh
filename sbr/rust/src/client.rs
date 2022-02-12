//! connect to a server (client.h wrapper)
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};

use crate::sbr;
use crate::str::NString;
use crate::{Error, Result};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Connector {
    server: Option<CString>,
    service: Option<CString>,
}

impl Connector {
    pub fn new() -> Self {
        Self {
            server: None,
            service: None,
        }
    }

    /// Must be valid UTF-8.  All other error-checking happens in [Connector::connect].
    pub fn server(mut self, s: &str) -> Result<Self> {
        self.server = Some(CString::new(s)?);
        Ok(self)
    }

    /// Must be valid UTF-8.  All other error-checking happens in [Connector::connect].
    pub fn service(mut self, s: &str) -> Result<Self> {
        self.service = Some(CString::new(s)?);
        Ok(self)
    }

    /// Panics if called without setting server.  Don't do that.
    pub fn get_server(&self) -> &CStr {
        self.server
            .as_ref()
            .expect("get_server called without server")
    }

    /// `connect(2)` to specified [Connector::server] and [Connector::service] and return the socket.
    /// Panics if called without setting server and service
    pub fn connect(&self) -> Result<std::os::unix::io::RawFd> {
        let server_ptr = self
            .server
            .as_ref()
            .expect("connect called without server")
            .as_ptr() as *const c_char;
        let service_ptr = self
            .service
            .as_ref()
            .expect("connect called without service")
            .as_ptr() as *const c_char;
        // popsbr.c uses BUFSIZ which is 1024 (at least on FreeBSD 12.2).
        let error_message_size: c_int = 1024;
        let mut error_message = NString::with_capacity(error_message_size as usize);
        error_message.push_ascii_str("client() provided no error message")?;
        let mut error_message_raw = error_message.into_unsafe();
        let socket = {
            let error_message_raw_ptr = error_message_raw.mut_ptr() as *mut c_char;
            unsafe {
                sbr::client(
                    server_ptr,
                    service_ptr,
                    error_message_raw_ptr,
                    error_message_size,
                    1,
                )
            }
        };
        if socket < 0 {
            let error_message = unsafe { error_message_raw.to_nstring_sized_by_null_byte()? };
            Err(Error::from(error_message))
        } else {
            Ok(socket)
        }
    }
}

impl Default for Connector {
    fn default() -> Self {
        Self::new()
    }
}
