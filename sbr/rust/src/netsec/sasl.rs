//! SASL routines
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_uchar, c_uint, c_void};

use crate::{sbr, Netsec};

use super::*;

pub type Result<T, E> = std::result::Result<T, Error<E>>;
pub enum Error<E> {
    /// an error you returned from a [Callback] method
    Callback(E),
    /// an error [Authenticator::negotiate_sasl] encountered
    Internal(crate::Error),
}

impl<E> From<crate::Error> for Error<E> {
    fn from(e: crate::Error) -> Self {
        Error::Internal(e)
    }
}

impl From<Error<crate::Error>> for crate::Error {
    fn from(e: Error<crate::Error>) -> Self {
        match e {
            Error::Internal(e) => e,
            Error::Callback(e) => e,
        }
    }
}

/// Reading netsec.h is required at this point.
///
/// You can pass errors back out to yourself by returning [Error::Callback] from any of these
/// methods and [Authenticator::negotiate_sasl] will return it to you.
pub trait Callback<E> {
    /// See `NETSEC_SASL_START`.
    fn start(
        &mut self,
        nsc: &mut Netsec,
        selected_mechanism: &str,
        message: &[u8],
    ) -> Result<(), E>;
    /// See `NETSEC_SASL_READ`.
    fn read(&mut self, nsc: &mut Netsec) -> Result<Vec<u8>, E>;
    /// See `NETSEC_SASL_WRITE`.
    fn write(&mut self, nsc: &mut Netsec, mesage: &[u8]) -> Result<(), E>;
    /// See `NETSEC_SASL_FINISH`.
    fn finish(&mut self, nsc: &mut Netsec) -> Result<(), E>;
    /// See `NETSEC_SASL_CANCEL`.
    fn cancel(&mut self) -> Result<(), E>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum Mechanism {
    Plain,
    // TODO replace with OAuthBearer
    XOAuth2,
}

impl std::fmt::Display for Mechanism {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Plain => "PLAIN",
            Self::XOAuth2 => "XOAUTH2",
        })
    }
}

/// Use in conjunction with your [Callback] impl to negotiate authentication with SASL.
#[derive(Debug)]
pub struct Authenticator {
    nsc: Netsec,
    preferred_mech: CString,
    server_mechlist: CString,
    service: CString,
}

impl Authenticator {
    /// Return a line of text from the server.  Useful with [Authenticator::write_and_flush] for SASL.
    pub fn read_line(&mut self) -> crate::Result<&mut str> {
        self.nsc.read_line()
    }

    /// Return a line of text from the server.  Useful with [Authenticator::read_line] for SASL.
    pub fn write_and_flush(&mut self, data: &[u8]) -> crate::Result<()> {
        self.nsc.write_and_flush(data)
    }

    pub fn server_supported_sasl_mechanisms<T: std::iter::Iterator<Item = Mechanism>>(
        mut self,
        value: T,
    ) -> Self {
        self.server_mechlist = CString::new(
            value
                .map(|mech| mech.to_string())
                .collect::<Vec<_>>()
                .join(" "),
        )
        .expect("sasl::Mechanism::to_string never to return null bytes");
        self
    }

    /// Drive [Callback] to negotiate SASL.
    /// If any of your [Callback] methods return [Error::Callback], return that error to you.
    pub fn negotiate_sasl<E, T: Callback<E>>(
        mut self,
        // Used to lookup credentials, but under the hood, through globals.
        _nmh: &crate::Context,
        sasl_callback: &mut T,
    ) -> Result<Netsec, E> {
        let nsc = self.nsc.nsc;
        let mut callback_data = CallbackData {
            netsec: &mut self.nsc,
            callback: sasl_callback,
            error: None,
        };
        let mut errstr = ErrorString::new();
        let mut status = {
            let service = self.service.as_ptr();
            let preferred_mech = if self.preferred_mech.as_bytes().is_empty() {
                std::ptr::null()
            } else {
                self.preferred_mech.as_ptr()
            };
            let context = &mut callback_data as *mut _ as *mut c_void;
            unsafe {
                sbr::netsec_set_sasl_params(
                    nsc,
                    service,
                    preferred_mech,
                    Some(netsec_sasl_callback::<E, T>),
                    context,
                    errstr.pointer(),
                )
            }
        };
        if status != 0 {
            return Err(Error::Internal(errstr.into()));
        }
        let mut errstr = ErrorString::new();
        status = unsafe {
            sbr::netsec_negotiate_sasl(nsc, self.server_mechlist.as_ptr(), errstr.pointer())
        };
        if let Some(e) = callback_data.error {
            Err(e)
        } else if status != 0 {
            Err(Error::Internal(errstr.into()))
        } else {
            Ok(self.nsc)
        }
    }

    pub fn skip_sasl(self) -> Netsec {
        self.nsc
    }
}

#[derive(Debug)]
pub(super) struct AuthenticatorBuilder {
    pub(super) preferred_mech: CString,
    pub(super) service: CString,
}

impl AuthenticatorBuilder {
    pub fn build(self, nsc: Netsec) -> Authenticator {
        Authenticator {
            nsc,
            preferred_mech: self.preferred_mech,
            server_mechlist: empty_cstring(),
            service: self.service,
        }
    }
}

struct CallbackData<'a, E, T: Callback<E>> {
    netsec: &'a mut Netsec,
    callback: &'a mut T,
    error: Option<Error<E>>,
}

unsafe extern "C" fn netsec_sasl_callback<E, T: Callback<E>>(
    mtype: sbr::SaslMessageType,
    indata: *const c_uchar,
    indatasize: c_uint,
    outdata: *mut *mut c_uchar,
    outdatasize: *mut c_uint,
    context: *mut c_void,
    _: *mut *mut c_char,
) -> c_int {
    let nsc_callback = &mut *(context as *mut CallbackData<E, T>);
    match dispatch_netsec_sasl_callback(
        nsc_callback.netsec,
        nsc_callback.callback,
        mtype,
        indata,
        indatasize,
        outdata,
        outdatasize,
    ) {
        Err(e) => {
            nsc_callback.error = Some(e);
            -1
        }
        _ => 0,
    }
}

fn u8_slice_from_cuchar_cuint<'a>(data: *const c_uchar, len: c_uint) -> &'a [u8] {
    if len > 0 {
        let len_usize = len as usize;
        unsafe { std::slice::from_raw_parts(data, len_usize) }
    } else {
        &[]
    }
}

fn dispatch_netsec_sasl_callback<E, T: Callback<E>>(
    nsc: &mut Netsec,
    callback: &mut T,
    mtype: sbr::SaslMessageType,
    indata: *const c_uchar,
    indatasize: c_uint,
    _outdata: *mut *mut c_uchar,
    _outdatasize: *mut c_uint,
) -> Result<(), E> {
    match mtype {
        sbr::NETSEC_SASL_START => {
            let cstr = unsafe { CStr::from_ptr(sbr::netsec_get_sasl_mechanism(nsc.nsc)) };
            let selected_mech: &str = std::str::from_utf8(cstr.to_bytes())
                .expect("SASL mechanism never to return null bytes");
            callback.start(
                nsc,
                selected_mech,
                u8_slice_from_cuchar_cuint(indata, indatasize),
            )
        }
        sbr::NETSEC_SASL_READ => {
            todo!("NETSEC_SASL_READ")
            // let result: Result<Vec<u8>, E> = callback.read(nsc);
            // match result {
            //     Ok(mut bytes) => {
            //         let len_c: c_uint = bytes.len().try_into()?;
            //         let bytes_ptr = bytes.as_mut_ptr();
            //         unsafe {
            //             *outdatasize = len_c;
            //             *outdata = bytes_ptr;
            //         }
            //         Ok(())
            //     }
            //     Err(e) => Err(e),
            // }
        }
        sbr::NETSEC_SASL_WRITE => {
            todo!("NETSEC_SASL_WRITE")
            // callback.write(nsc, u8_slice_from_cuchar_cuint(indata, indatasize))
        }
        sbr::NETSEC_SASL_FINISH => callback.finish(nsc),
        sbr::NETSEC_SASL_CANCEL => todo!("NETSEC_SASL_CANCEL"),
        _ => Err(Error::Internal(crate::Error::new(format!(
            "illegal sasl_message_type {}",
            mtype,
        )))),
    }
}
