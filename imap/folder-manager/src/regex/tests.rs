use std::ffi::CString;

use super::*;

#[test]
fn matched() {
    let re = Regex::compile(CString::new(".").unwrap().as_c_str());
    assert!(re.matches("."));
}

#[test]
fn not() {
    let re = Regex::compile(CString::new("nah").unwrap().as_c_str());
    assert!(!re.matches("."));
}
