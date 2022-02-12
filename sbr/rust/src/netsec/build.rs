//! [crate::Netsec] builder
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::convert::TryInto;
use std::ffi::{CStr, CString};
use std::os::raw::c_int;

use crate::{sbr, Result};

use super::*;

// We could use state transitions to prevent callers from bugs such as
// attempting to negotiate TLS without first setting a host, but this is not
// some published API with goals of stability, but internal, so we know the
// cost of Holding It Wrong is not a subtle crash mid-operation, but merely an
// obvious crash at startup.

/// This is fragile.
#[derive(Debug)]
pub struct Builder {
    pub(super) nsc: crate::Netsec,
    pub(super) skip_cert_checks: bool,
    pub(super) sasl: sasl::AuthenticatorBuilder,
}

impl Builder {
    /// Must be valid UTF-8.  All other error-checking happens after [Builder::connect].
    pub fn host(self, host: &CStr) -> Self {
        // The CString doesn't need to live past this scope because netsec_set_hostname makes its own copy.
        let csptr = host.as_ptr();
        unsafe {
            sbr::netsec_set_hostname(self.nsc.nsc, csptr);
        }
        self
    }

    /// `timeout` must be representable as a 32-bit integer of seconds.
    pub fn timeout(self, timeout: std::time::Duration) -> Result<Self> {
        let timeout_c: c_int = timeout.as_secs().try_into()?;
        unsafe { sbr::netsec_set_timeout(self.nsc.nsc, timeout_c) }
        Ok(self)
    }

    /// Enable logging of traffic to the standard error.
    pub fn snoop(self) -> Self {
        unsafe { sbr::netsec_set_snoop(self.nsc.nsc, 1) }
        self
    }

    /// I wouldn't.
    pub fn skip_certificate_checks(mut self) -> Self {
        self.skip_cert_checks = true;
        self
    }

    /// Must be valid UTF-8.  All other error-checking happens after [crate::netsec::sasl::Authenticator::negotiate_sasl].
    pub fn sasl_service(mut self, value: &str) -> Result<Self> {
        self.sasl.service = CString::new(value)?;
        Ok(self)
    }

    /// Must be valid UTF-8.  All other error-checking happens after [crate::netsec::sasl::Authenticator::negotiate_sasl].
    pub fn sasl_userid(self, userid: &str) -> Result<Self> {
        // The CString doesn't need to live past this scope because netsec_set_userid makes its own copy.
        let cs = CString::new(userid)?;
        let csptr = cs.as_ptr();
        unsafe {
            sbr::netsec_set_userid(self.nsc.nsc, csptr);
        }
        Ok(self)
    }

    /// Must be valid UTF-8.  All other error-checking happens after [crate::netsec::sasl::Authenticator::negotiate_sasl].
    pub fn sasl_prefer_mechanism(&mut self, value: &str) -> Result<()> {
        self.sasl.preferred_mech = CString::new(value)?;
        Ok(())
    }

    /// Must be valid UTF-8.  All other error-checking happens after [crate::netsec::sasl::Authenticator::negotiate_sasl].
    pub fn sasl_oauth_service(&mut self, value: &str) -> Result<()> {
        // The CString doesn't need to live past this scope because netsec_set_userid makes its own copy.
        let cs = CString::new(value)?;
        let csptr = cs.as_ptr();
        let status = unsafe { sbr::netsec_set_oauth_service(self.nsc.nsc, csptr) };
        if status < 0 {
            todo!("nmh not built with OAuth support");
        }
        Ok(())
    }

    /// `connect(2)` via the [crate::client::Connector] and return
    /// [tls::Connector] for negotiating TLS.
    pub fn connect(self, connector: crate::client::Connector) -> Result<tls::Connector> {
        let socket: std::os::unix::io::RawFd = connector.connect()?;
        unsafe { sbr::netsec_set_fd(self.nsc.nsc, socket, socket) }
        Ok(tls::Connector { builder: self })
    }

    pub(super) fn new() -> Self {
        Builder {
            nsc: crate::Netsec::new(),
            skip_cert_checks: false,
            sasl: sasl::AuthenticatorBuilder {
                preferred_mech: empty_cstring(),
                service: empty_cstring(),
            },
        }
    }
}
