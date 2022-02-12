use super::*;

mod nstring {
    use super::*;

    /// Test [NString] starting out holding N bytes, and then being shortened to fewer bytes.
    #[test]
    fn long_then_short() {
        let mut ns = NString::new();
        ns.push_ascii_str("this many bytes").unwrap();
        let mut raw = ns.into_unsafe();
        sprintf(raw.mut_ptr(), b"fewer bytes\0");
        ns = unsafe { raw.to_nstring_sized_by_null_byte() }.unwrap();
        // The reachable part of the NString is short.
        assert_eq!("fewer bytes", ns.as_str());
        // The stale bytes remain untouched but unaccessed in the underlying buffer.
        assert_eq!(b"fewer bytes\0tes\0", &ns.data[..]);
    }
}

fn sprintf(format: *mut std::os::raw::c_uchar, s: &[u8]) {
    unsafe {
        libc::sprintf(
            format as *mut std::os::raw::c_char,
            s.as_ptr() as *const std::os::raw::c_char,
        )
    };
}
