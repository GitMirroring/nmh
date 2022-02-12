//! netsec [Connector]
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use crate::sbr;

use super::*;

#[derive(Debug)]
pub struct Connector {
    pub(super) builder: Builder,
}

impl Connector {
    /// Return a line of text from the server.  Useful with [Connector::write_and_flush] for STARTTLS.
    pub fn read_line(&mut self) -> crate::Result<&mut str> {
        self.builder.nsc.read_line()
    }

    /// Return a line of text from the server.  Useful with [Connector::read_line] for STARTTLS.
    pub fn write_and_flush(&mut self, data: &[u8]) -> crate::Result<()> {
        self.builder.nsc.write_and_flush(data)
    }

    /// I wouldn't.
    pub fn skip_tls(self) -> sasl::Authenticator {
        self.builder.sasl.build(self.builder.nsc)
    }

    /// Negotiate TLS and prepare for authentication.
    pub fn negotiate_tls(self) -> crate::Result<sasl::Authenticator> {
        let mut errstr = ErrorString::new();
        let mut status = {
            unsafe {
                sbr::netsec_set_tls(
                    self.builder.nsc.nsc,
                    1,
                    if self.builder.skip_cert_checks { 1 } else { 0 },
                    errstr.pointer(),
                )
            }
        };
        if status != 0 {
            return Err(errstr.into());
        }
        let mut errstr = ErrorString::new();
        status = unsafe { sbr::netsec_negotiate_tls(self.builder.nsc.nsc, errstr.pointer()) };
        if status != 0 {
            return Err(errstr.into());
        }
        Ok(self.builder.sasl.build(self.builder.nsc))
    }
}
