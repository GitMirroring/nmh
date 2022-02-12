use nmh::base64::encode_raw;

const DECODED: &[u8] = b"some bytes\nand lines\r\nbut mixed up";
const DECODED_EMBEDDED_NULL: &[u8] =
    b"some bytes\nand lines\r\nbut mixed up\0was that a null";
static ENCODED: &str = "c29tZSBieXRlcwphbmQgbGluZXMNCmJ1dCBtaXhlZCB1cA==";
static ENCODED_EMBEDDED_NULL: &str =
    "c29tZSBieXRlcwphbmQgbGluZXMNCmJ1dCBtaXhlZCB1cAB3YXMgdGhhdCBhIG51bGw=";

#[test]
fn round_trip_encode_raw() {
    assert_eq!(encode_raw(DECODED).as_str(), ENCODED);
}

#[test]
fn round_trip_embedded_null() {
    assert_eq!(
        encode_raw(DECODED_EMBEDDED_NULL).as_str(),
        ENCODED_EMBEDDED_NULL
    );
}
