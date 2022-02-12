//! routines for converting to base64 (base64.h wrapper)
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use crate::sbr;
use crate::str::{NString, UnsafeNString};

pub fn encode_raw(bytes: &[u8]) -> NString {
    let len = base64_size(bytes.len());
    let mut b64_raw: UnsafeNString = NString::with_capacity(len).into_unsafe();
    let b64_raw_unowned_ptr: *mut std::os::raw::c_uchar = b64_raw.mut_ptr();
    unsafe {
        sbr::writeBase64raw(
            bytes.as_ptr(),
            bytes.len(),
            b64_raw_unowned_ptr,
        );
    }
    unsafe { b64_raw.to_nstring(len) }.expect("writeBase64raw writes ASCII")
}

// copied from base64.h
fn base64_size(x: usize) -> usize {
    ((x + 2) / 3) * 4
}
