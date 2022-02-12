use std::convert::TryFrom as _;

use nmh::str::*;

mod nstring {
    use super::*;

    #[test]
    fn empty() {
        assert!(NString::with_capacity(1).as_str().is_empty());
    }

    #[test]
    fn capacity_zero_is_empty() {
        assert!(NString::with_capacity(0).as_str().is_empty());
    }

    #[test]
    fn push_str_non_ascii() {
        let mut ns = NString::new();
        assert_eq!(
            "not ASCII:  ¯\\_(ツ)_/¯",
            ns.push_ascii_str(SHRUG).unwrap_err().to_string()
        );
    }

    #[test]
    fn sprintf_non_ascii() {
        let mut shrug = SHRUG.as_bytes().to_vec();
        shrug.push(0);
        let ns = NString::with_capacity(32);
        let mut raw = ns.into_unsafe();
        sprintf(raw.mut_ptr(), &shrug);
        assert_eq!(
            "not ASCII:  ¯\\_(ツ)_/¯",
            unsafe { raw.to_nstring_sized_by_null_byte() }
                .unwrap_err()
                .to_string()
        );
    }

    #[test]
    #[should_panic(expected = "UnsafeNString lacks null byte; buffer overrun likely")]
    fn missing_null_byte() {
        let ns = NString::with_capacity(0);
        let mut raw = ns.into_unsafe();
        unsafe {
            *(raw.mut_ptr()) = 1;
            raw.to_nstring_sized_by_null_byte().unwrap();
        }
    }

    #[test]
    #[should_panic(expected = "10 >= 1; buffer overrun likely")]
    fn too_many_bytes() {
        let ns = NString::with_capacity(0);
        let raw = ns.into_unsafe();
        unsafe { raw.to_nstring(10).unwrap() };
    }

    #[test]
    fn deref_mut() {
        let mut ns = NString::new();
        ns.push_ascii_str("foo").unwrap();
        let mut_str: &mut str = &mut ns;
        mut_str.make_ascii_uppercase();
        assert_eq!("FOO", ns.as_str());
    }

    mod with_free {
        use super::*;

        #[test]
        fn to_string_with_null() {
            assert_eq!(
                "BUG: TryFrom<NStringWithFree> for String buffer pointer is null",
                String::try_from(NStringWithFree::new())
                    .unwrap_err()
                    .to_string(),
            );
        }
    }
}

const SHRUG: &str = "¯\\_(ツ)_/¯";

fn sprintf(format: *mut std::os::raw::c_uchar, s: &[u8]) {
    unsafe {
        libc::sprintf(
            format as *mut std::os::raw::c_char,
            s.as_ptr() as *const std::os::raw::c_char,
        )
    };
}
