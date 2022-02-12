use super::*;

mod read_message {
    use super::*;

    mod read_buffer {
        use super::*;

        #[test]
        fn too_small() {
            let mut buf = [0_u8; 1];
            let s: Vec<u8> = b"len:11\na:b\n".to_vec();
            assert_eq!(
                "protocol error:  can't find newline within 1 bytes",
                read_message(&mut buf, &mut std::io::Cursor::new(s))
                    .unwrap_err()
                    .to_string()
            )
        }

        #[test]
        fn zero_sized() {
            let mut buf = [0_u8; 0];
            let s: Vec<u8> = b"len:11\na:b\n".to_vec();
            assert_eq!(
                "protocol error:  zero bytes read",
                read_message(&mut buf, &mut std::io::Cursor::new(s))
                    .unwrap_err()
                    .to_string()
            )
        }
    }

    mod message {
        use super::*;

        #[test]
        fn empty() {
            let mut buf = [0_u8; 64];
            let s: Vec<u8> = b"".to_vec();
            assert_eq!(
                "protocol error:  zero bytes read",
                read_message(&mut buf, &mut std::io::Cursor::new(s))
                    .unwrap_err()
                    .to_string()
            )
        }

        #[test]
        fn too_short() {
            let mut buf = [0_u8; 64];
            let s: Vec<u8> = b"bad\n".to_vec();
            assert_eq!(
                "protocol error:  shortest possible message is 6 bytes not 4:  bad\n",
                read_message(&mut buf, &mut std::io::Cursor::new(s))
                    .unwrap_err()
                    .to_string()
            )
        }

        #[test]
        fn bad() {
            let mut buf = [0_u8; 64];
            let s: Vec<u8> = b"bad:things\n".to_vec();
            assert_eq!(
                "protocol error:  must start with len not bad:things\n",
                read_message(&mut buf, &mut std::io::Cursor::new(s))
                    .unwrap_err()
                    .to_string()
            )
        }

        #[test]
        fn bad_len() {
            let mut buf = [0_u8; 64];
            let s: Vec<u8> = b"len:what\n".to_vec();
            assert_eq!(
                "protocol error:  parse len component of message:  len:what\n:  invalid digit found in string",
                read_message(&mut buf, &mut std::io::Cursor::new(s))
                    .unwrap_err()
                    .to_string()
            )
        }
    }
}
