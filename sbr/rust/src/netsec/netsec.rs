// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::os::raw::{c_char, c_int, c_void};

use crate::sbr;

use super::{Builder, ErrorString};

#[derive(Debug)]
pub struct Netsec {
    pub(super) nsc: *mut sbr::netsec_context,
    last_write_ends_with_crlf: bool,
}

impl Netsec {
    pub fn builder() -> Builder {
        Builder::new()
    }

    /// Safe due to mutable borrow: you can't call this a second time and
    /// invalidate a previously stored &str reference.
    pub fn read_line(&mut self) -> crate::Result<&mut str> {
        let as_char_ptr: *mut c_char = self.read_line_raw()?;
        let as_u8_ptr = as_char_ptr as *mut u8;
        // TODO underlying netsec knows len and should return it
        let as_u8_slice: &mut [u8] =
            unsafe { std::slice::from_raw_parts_mut(as_u8_ptr, libc::strlen(as_char_ptr)) };
        // Skip the valid UTF-8 enforcement, as we're going to instead enforce valid ASCII.
        let as_str: &mut str = unsafe { std::str::from_utf8_unchecked_mut(as_u8_slice) };
        if !as_str.is_ascii() {
            Err(crate::Error::new(format!("not ASCII:  {}", as_str)))
        } else {
            Ok(as_str)
        }
    }

    pub fn read(&mut self, buffer: &mut [u8]) -> crate::Result<usize> {
        let mut errstr = ErrorString::new();
        let bytes_read: isize = {
            let buffer_c = buffer as *mut _ as *mut c_void;
            let buffer_len = buffer.len();
            unsafe { sbr::netsec_read(self.nsc, buffer_c, buffer_len, errstr.pointer()) }
        };
        if bytes_read < 0 {
            return Err(errstr.into());
        }
        Ok(bytes_read as usize)
    }

    pub fn write(&mut self, data: &[u8]) -> crate::Result<()> {
        self.last_write_ends_with_crlf = data.ends_with(b"\r\n");
        let mut errstr = ErrorString::new();
        let status = unsafe {
            sbr::netsec_write(
                self.nsc,
                data.as_ptr() as *const c_void,
                data.len(),
                errstr.pointer(),
            )
        };
        if status != 0 {
            Err(errstr.into())
        } else {
            Ok(())
        }
    }

    // TODO Tried to do this cleanly but the base64-decoding in netsec snoop is all tangled up.
    //  There's this generic callback mechanism but it's actually only used for base64-decoding.
    //  The snoop only happens in flush so we have to flush before clearing the decoding snoop callback.
    //  The snoop only happens anyway if there's a CRLF in the buffer.
    //  The "offset at which base64 data starts" is also computed from the start of a line.
    pub fn write_with_base64_at_offset_then_crlf_then_flush(
        &mut self,
        line: &str,
        mut offset: c_int,
    ) -> crate::Result<()> {
        assert!(line.ends_with("\r\n"));
        let offset_c = &mut offset as *mut _ as *mut c_void;
        unsafe {
            sbr::netsec_set_snoop_callback(self.nsc, SNOOP_CALLBACK, offset_c);
        }
        // Hold onto the success or failure while we clear the callback.
        let result = self.write(line.as_bytes()).and_then(|_| self.flush());
        unsafe {
            sbr::netsec_set_snoop_callback(self.nsc, None, std::ptr::null_mut());
        }
        result
    }

    pub fn flush(&mut self) -> crate::Result<()> {
        if !self.last_write_ends_with_crlf {
            // I reliably triggered a runaway memory allocation when testing
            // refile -file on Gandi, but only on Gandi.  Why?
            // TODO Come up with reliable test and fix the underlying bug.
            todo!("flush may call snoop which may crash if the buffer doesn't end with CRLF");
        }

        let mut errstr = ErrorString::new();
        let status = { unsafe { sbr::netsec_flush(self.nsc, errstr.pointer()) } };
        if status != 0 {
            return Err(errstr.into());
        }
        Ok(())
    }

    pub fn write_and_flush(&mut self, data: &[u8]) -> crate::Result<()> {
        self.write(data)?;
        self.flush()
    }

    pub(super) fn new() -> Self {
        Self {
            nsc: unsafe { sbr::netsec_init() },
            last_write_ends_with_crlf: false,
        }
    }

    fn read_line_raw(&mut self) -> crate::Result<*mut c_char> {
        let mut len: usize = 0;
        let mut errstr = ErrorString::new();
        let line: *mut c_char = {
            let len_c = &mut len as *mut _;
            unsafe { sbr::netsec_readline(self.nsc, len_c, errstr.pointer()) }
        };
        if line.is_null() {
            return Err(errstr.into());
        }
        Ok(line)
    }
}

impl Drop for Netsec {
    fn drop(&mut self) {
        unsafe {
            sbr::netsec_shutdown(self.nsc);
        }
    }
}

const SNOOP_CALLBACK: sbr::NetsecSnoopCallback = Some(sbr::netsec_b64_snoop_decoder);
