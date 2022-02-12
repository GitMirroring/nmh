use nmh::message;
use nmhimaptypes::Uid;

use super::*;

#[test]
fn msgnum_to_bytes_1() {
    assert_eq!(ONE_BYTES, msgnum_to_bytes(message::Number::one()));
}

#[test]
fn uid_to_bytes_1() {
    assert_eq!(ONE_BYTES, uid_to_bytes(uid()));
}

mod bytes_to {
    use super::*;

    mod uid {
        use super::*;

        #[test]
        fn one() {
            assert_eq!(uid(), bytes_to_uid(&ONE_BYTES));
        }

        #[test]
        #[should_panic(expected = "4 bytes: TryFromSliceError(())")]
        fn zero_bytes() {
            bytes_to_uid(&[]);
        }

        #[test]
        #[should_panic(expected = "4 bytes: TryFromSliceError(())")]
        fn too_few_bytes() {
            bytes_to_uid(&[1]);
        }

        #[test]
        #[should_panic(expected = "4 bytes: TryFromSliceError(())")]
        fn too_many_bytes() {
            bytes_to_uid(&[1, 0, 0, 0, 0]);
        }

        #[test]
        #[should_panic(expected = "UID > 0")]
        fn zero() {
            bytes_to_uid(&[0, 0, 0, 0]);
        }
    }

    mod msgnum {
        use super::*;

        #[test]
        fn one() {
            assert_eq!(message::Number::one(), bytes_to_msgnum(&ONE_BYTES));
        }

        #[test]
        #[should_panic(expected = "4 bytes: TryFromSliceError(())")]
        fn zero_bytes() {
            bytes_to_msgnum(&[]);
        }

        #[test]
        #[should_panic(expected = "4 bytes: TryFromSliceError(())")]
        fn too_few_bytes() {
            bytes_to_msgnum(&[1]);
        }

        #[test]
        #[should_panic(expected = "4 bytes: TryFromSliceError(())")]
        fn too_many_bytes() {
            bytes_to_msgnum(&[1, 0, 0, 0, 0]);
        }

        #[test]
        #[should_panic(expected = "message number > 0")]
        fn zero() {
            bytes_to_msgnum(&[0, 0, 0, 0]);
        }
    }
}

#[cfg(target_endian = "little")]
const ONE_BYTES: [u8; 4] = [1, 0, 0, 0];
// XXX UNTESTED
#[cfg(target_endian = "big")]
const ONE_BYTES: [u8; 4] = [0, 0, 0, 1];

fn uid() -> Uid {
    Uid::from(std::num::NonZeroU32::new(1).unwrap())
}
