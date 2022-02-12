use std::error::Error;

use nmh::client::*;

#[test]
fn server_null_byte() {
    let e = Connector::new()
        .service("imap")
        .unwrap()
        .server("\0")
        .expect_err("need error");
    let source = e.source().expect(&format!("need source in {:?}", e));
    assert_eq!(
        0,
        (*source)
            .downcast_ref::<std::ffi::NulError>()
            .expect(&format!("need NulError:  {:?}", source))
            .nul_position()
    )
}

#[test]
fn service_null_byte() {
    let e = Connector::new()
        .server("localhost")
        .unwrap()
        .service("\0")
        .expect_err("need error");
    let source = e.source().expect(&format!("need source in {:?}", e));
    assert_eq!(
        0,
        (*source)
            .downcast_ref::<std::ffi::NulError>()
            .expect(&format!("need NulError:  {:?}", source))
            .nul_position()
    )
}

#[test]
fn empty_strings() {
    assert_eq!(
        "Internal error: NULL server name passed to client()",
        Connector::new()
            .server("")
            .unwrap()
            .service("")
            .unwrap()
            .connect()
            .expect_err("need error")
            .to_string()
    )
}
