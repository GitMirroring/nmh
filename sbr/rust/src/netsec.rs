//! network-security library routines (netsec.h wrapper)
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.
//!
//! This is a wrapper around netsec, a common set of routines to handle network security for things
//! like SASL and OpenSSL.  See netsec.h for more information.
//!
//! Start with [crate::Netsec::builder].
//!
//! # Examples
//!
//! ```ignore
//! use nmh::{client, netsec, Netsec};
//!
//! let mut builder: netsec::Builder = Netsec::builder()
//!     .host(&std::ffi::CString::new("hostname")?);
//! let mut connector: netsec::tls::Connector = builder.connect(client::Connector::new().server("...")?.build());
//! let mut authenticator: netsec::sasl::Authenticator = connector.negotiate_tls()?;
//! let mut nsc: Netsec = authenticator.negotiate_sasl(&context, &mut my_callback)?;
//! ```

mod build;
pub(crate) mod netsec;
pub mod sasl;
pub mod tls;

pub use build::Builder;

type ErrorString = crate::str::NStringWithFree;

fn empty_cstring() -> std::ffi::CString {
    std::ffi::CString::new("").expect("null byte in empty string")
}
