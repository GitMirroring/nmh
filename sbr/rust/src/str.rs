//! [String]-like types (and when to use them)
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

//! - Use [String] and [str] in pure Rust
//! - Use [std::ffi::CStr] to accept a reference to a null-terminated string owned in C.
//! - Use [std::ffi::CString] to pass a reference to a [str] to C, but note that this makes a copy.  If this
//!   should become a problem, [NString] is ready to support this case.
//! - Use [NString] to pass a mutable reference to a buffer into which C may write a null-terminated string.
//! - Use [NStringWithFree] to accept ownership of a null-terminated string from C, to be freed with sbr::free

use crate::Error;

// TODO implement more String-like behaviors as needed, for individual types and for OrString.
//  Consider putting those behaviors into a StringLike trait.

// TODO could easily split into ASCIIString and UTF8String if needed.
/// Like String but always with a final null byte for no-copy use with C-style functions, and always containing only ASCII.
pub struct NString {
    // INVARIANT: data.len() > len
    // While this starts out all zero, it is possible for bytes between len and data.len() to be non-zero, for example:
    //  sprintf(nstring.mut_ptr(), b"this many bytes\0");
    //  sprintf(nstring.mut_ptr(), b"fewer bytes\0");
    // At this point, data is b"fewer bytes\0tes\0" and nstring.as_str() is "fewer bytes".
    data: Vec<u8>,
    len: usize,
}

impl NString {
    pub fn new() -> Self {
        Self::with_capacity(0)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            data: vec![0; capacity + 1],
            len: 0,
        }
    }

    pub fn push_ascii_str(&mut self, s: &str) -> Result<(), Error> {
        check_ascii(s.as_bytes())?;
        let new_len = self.len + s.len();
        // Resize, but only up.
        self.data
            .resize(std::cmp::max(self.data.len(), new_len + 1), 0);
        self.data[self.len..new_len].clone_from_slice(s.as_bytes());
        self.len = new_len;
        Ok(())
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        unsafe { std::str::from_utf8_unchecked(&self.data[..self.len]) }
    }

    /// Convert to [UnsafeNString] for ues with C.
    pub fn into_unsafe(self) -> UnsafeNString {
        UnsafeNString(self)
    }
}

impl Default for NString {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for NString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(f)
    }
}

impl std::ops::Deref for NString {
    type Target = str;
    #[inline]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl std::ops::DerefMut for NString {
    #[inline]
    fn deref_mut(&mut self) -> &mut str {
        unsafe { std::str::from_utf8_unchecked_mut(&mut self.data[..self.len]) }
    }
}

impl std::fmt::Display for NString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(f)
    }
}

/// Form of [NString] for use with C.
pub struct UnsafeNString(NString);

impl UnsafeNString {
    /// Return the mutable pointer to unsigned char.
    pub fn mut_ptr(&mut self) -> *mut std::os::raw::c_uchar {
        self.0.data.as_mut_ptr() as *mut std::os::raw::c_uchar
    }

    /// Convert back to [NString].  Unsafe because we can't know what whether your C library stomped
    /// all over everything.  `len` is the length of the string excluding the null byte.  `len`
    /// obviously MUST be less than the capacity of the underlying [NString], otherwise you've
    /// overrun the buffer!
    /// # Safety
    /// Safe only if caller avoids writing past the end of the buffer.
    pub unsafe fn to_nstring(self, len: usize) -> Result<NString, Error> {
        to_nstring(self, len)
    }

    /// Convert back to [NString].  Unsafe because we can't know what whether your C library stomped
    /// all over everything.  In this case, you promise to have placed a null byte after your
    /// string, and we will find it and use its offset as the string length.
    ///
    /// Doing this is discouraged; you probably already knew the length and lost it, and would be
    /// better off fixing that lossage.
    /// # Safety
    /// Safe only if caller includes a null byte and avoids writing past the end of the buffer.
    pub unsafe fn to_nstring_sized_by_null_byte(self) -> Result<NString, Error> {
        to_nstring_size_by_null_byte(self)
    }
}

pub enum OrString {
    N(NString),
    S(String),
}

impl std::ops::Deref for OrString {
    type Target = str;
    #[inline]
    fn deref(&self) -> &str {
        match self {
            Self::N(ns) => ns,
            Self::S(s) => s,
        }
    }
}

impl std::fmt::Debug for OrString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::N(ns) => f.debug_tuple("NString").field(ns).finish(),
            Self::S(s) => f.debug_tuple("String").field(s).finish(),
        }
    }
}

impl std::fmt::Display for OrString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self)
    }
}

impl From<String> for OrString {
    fn from(s: String) -> Self {
        Self::S(s)
    }
}

impl From<&str> for OrString {
    fn from(s: &str) -> Self {
        Self::S(s.to_owned())
    }
}

/// See module documentation.
/// WARNING: This frees the buffer, so only use when caller owns!
/// Don't reuse in order to avoid memory leak; in fact, this panics if you attempt reuse.
pub struct NStringWithFree {
    pointer: *mut std::os::raw::c_char,
    accessed: bool,
}

impl NStringWithFree {
    pub fn new() -> Self {
        Self {
            pointer: std::ptr::null::<*mut std::os::raw::c_char>() as *mut std::os::raw::c_char,
            accessed: false,
        }
    }

    pub fn pointer(&mut self) -> *mut *mut std::os::raw::c_char {
        assert!(
            !self.accessed,
            "reusing NStringWithFree risks leaking the buffer"
        );
        self.accessed = true;
        &mut self.pointer as *mut *mut _ as *mut *mut std::os::raw::c_char
    }
}

impl Default for NStringWithFree {
    fn default() -> Self {
        Self::new()
    }
}

impl std::convert::TryFrom<NStringWithFree> for String {
    type Error = Error;
    fn try_from(value: NStringWithFree) -> Result<Self, Self::Error> {
        if value.pointer.is_null() {
            return Err(Error::new(
                "BUG: TryFrom<NStringWithFree> for String buffer pointer is null",
            ));
        }
        unsafe { std::ffi::CStr::from_ptr(value.pointer) }
            .to_str()
            .map_err(Error::wrap)
            .map(|v| v.to_owned())
    }
}

impl Drop for NStringWithFree {
    fn drop(&mut self) {
        let void = self.pointer as *mut std::os::raw::c_void;
        unsafe { libc::free(void) }
    }
}

fn check_ascii(bytes: &[u8]) -> Result<(), Error> {
    let as_str: &str = unsafe { std::str::from_utf8_unchecked(bytes) };
    if !as_str.is_ascii() {
        Err(Error::new(format!("not ASCII:  {}", as_str)))
    } else {
        Ok(())
    }
}

fn to_nstring(mut rs: UnsafeNString, len: usize) -> Result<NString, Error> {
    assert!(
        len < rs.0.data.len(),
        "{} >= {}; buffer overrun likely",
        len,
        rs.0.data.len()
    );
    rs.0.len = len;
    check_ascii(&rs.0.data[..rs.0.len])?;
    Ok(rs.0)
}

fn to_nstring_size_by_null_byte(rs: UnsafeNString) -> Result<NString, Error> {
    let len: usize =
        rs.0.data
            .iter()
            .position(|c| *c == 0)
            .expect("UnsafeNString lacks null byte; buffer overrun likely");
    to_nstring(rs, len)
}

#[cfg(test)]
mod tests;
