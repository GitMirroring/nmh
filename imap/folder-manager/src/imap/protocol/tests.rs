use std::num::NonZeroU32;

use super::*;

mod capability {
    use super::*;

    mod greeting {
        use super::*;

        fn read_greeting_as_debug_string(s: &str) -> String {
            let mut owned = s.to_owned();
            format!("{:?}", read_greeting(&mut owned).unwrap())
        }

        #[test]
        fn panda_preauth() {
            assert_eq!(
                "PreAuth(Capability([IMAP4Rev1, UIDPlus]))",
                read_greeting_as_debug_string("* PREAUTH [CAPABILITY IMAP4REV1 I18NLEVEL=1 LITERAL+ IDLE UIDPLUS NAMESPACE CHILDREN MAILBOX-REFERRALS BINARY UNSELECT WITHIN SORT THREAD=REFERENCES THREAD=ORDEREDSUBJECT MULTIAPPEND SCAN] Pre-authenticated")
            )
        }

        #[test]
        fn dovecot() {
            assert_eq!(
                "Ok(Capability([Auth(Plain), IMAP4Rev1, StartTLS, SASLIR]))",
                read_greeting_as_debug_string("* OK [CAPABILITY IMAP4rev1 SASL-IR LOGIN-REFERRALS ID ENABLE IDLE LITERAL+ STARTTLS AUTH=PLAIN] Dovecot ready.")
            )
        }

        #[test]
        fn cyrus() {
            assert_eq!(
                "Ok(Capability([Auth(Plain), IMAP4Rev1, SASLIR]))",
                read_greeting_as_debug_string("* OK [CAPABILITY IMAP4rev1 LITERAL+ ID ENABLE AUTH=SCRAM-SHA-1 AUTH=SCRAM-SHA-256 AUTH=DIGEST-MD5 AUTH=CRAM-MD5 AUTH=NTLM AUTH=PLAIN AUTH=LOGIN SASL-IR] Cyrus IMAP 3.2.3 server ready")
            )
        }

        #[test]
        fn gandi() {
            assert_eq!(
                "Ok(Capability([Auth(Plain), IMAP4Rev1, StartTLS, SASLIR]))",
                read_greeting_as_debug_string("* OK [CAPABILITY IMAP4rev1 SASL-IR LOGIN-REFERRALS ID ENABLE IDLE LITERAL+ STARTTLS AUTH=PLAIN] Dovecot ready.")
            )
        }

        #[test]
        fn gmail_omits_capabilities() {
            assert_eq!(
                "Ok(Unknown)",
                read_greeting_as_debug_string(
                    "* OK Gimap ready for requests from 70.237.130.101 z4mb18213485oce"
                )
            )
        }
    }

    mod auth_response {
        use super::*;

        fn read_response_as_debug_string(s: &str) -> String {
            match read_response(s).unwrap() {
                ReadResult::Response(response) => format!("{:?}", response),
                ReadResult::CommandContinuationRequest => {
                    panic!("don't want CommandContinuationRequest")
                }
                ReadResult::FetchBytes(_, _, _) => panic!("don't want FetchBytes"),
                ReadResult::NeedBytes(_, _) => panic!("don't want NeedBytes"),
                ReadResult::NeedLine(_) => panic!("don't want NeedLine"),
            }
        }

        #[test]
        fn authenticate_dovecot() {
            assert_eq!(
                "TaggedStatus(\"1\", Ok(Capability([ESearch, IMAP4Rev1, Move, SASLIR, UIDPlus])))",
                read_response_as_debug_string("1 OK [CAPABILITY IMAP4rev1 SASL-IR LOGIN-REFERRALS ID ENABLE IDLE SORT SORT=DISPLAY THREAD=REFERENCES THREAD=REFS THREAD=ORDEREDSUBJECT MULTIAPPEND URL-PARTIAL CATENATE UNSELECT CHILDREN NAMESPACE UIDPLUS LIST-EXTENDED I18NLEVEL=1 CONDSTORE QRESYNC ESEARCH ESORT SEARCHRES WITHIN CONTEXT=SEARCH LIST-STATUS BINARY MOVE SNIPPET=FUZZY PREVIEW=FUZZY STATUS=SIZE SAVEDATE LITERAL+ NOTIFY] Logged in")
            )
        }

        #[test]
        fn authenticate_cyrus() {
            assert_eq!(
                "TaggedStatus(\"1\", Ok(Capability([ESearch, IMAP4Rev1, Move, UIDPlus])))",
                read_response_as_debug_string("1 OK [CAPABILITY IMAP4rev1 LITERAL+ ID ENABLE ACL RIGHTS=kxten QUOTA MAILBOX-REFERRALS NAMESPACE UIDPLUS NO_ATOMIC_RENAME UNSELECT CHILDREN MULTIAPPEND BINARY CATENATE CONDSTORE ESEARCH SEARCH=FUZZY SORT SORT=MODSEQ SORT=DISPLAY SORT=UID THREAD=ORDEREDSUBJECT THREAD=REFERENCES THREAD=REFS ANNOTATE-EXPERIMENT-1 METADATA LIST-EXTENDED LIST-STATUS LIST-MYRIGHTS LIST-METADATA WITHIN QRESYNC SCAN XLIST XMOVE MOVE SPECIAL-USE CREATE-SPECIAL-USE DIGEST=SHA1 X-REPLICATION STATUS=SIZE OBJECTID SAVEDATE X-CREATEDMODSEQ PREVIEW=FUZZY URLAUTH URLAUTH=BINARY LOGINDISABLED COMPRESS=DEFLATE X-QUOTA=STORAGE X-QUOTA=MESSAGE X-QUOTA=X-ANNOTATION-STORAGE X-QUOTA=X-NUM-FOLDERS IDLE] Success (no protection)")
            )
        }

        #[test]
        fn authenticate_gandi() {
            assert_eq!(
                "TaggedStatus(\"1\", Ok(Capability([ESearch, IMAP4Rev1, Move, SASLIR, UIDPlus])))",
                read_response_as_debug_string("1 OK [CAPABILITY IMAP4rev1 SASL-IR LOGIN-REFERRALS ID ENABLE IDLE SORT SORT=DISPLAY THREAD=REFERENCES THREAD=REFS THREAD=ORDEREDSUBJECT MULTIAPPEND URL-PARTIAL CATENATE UNSELECT CHILDREN NAMESPACE UIDPLUS LIST-EXTENDED I18NLEVEL=1 CONDSTORE QRESYNC ESEARCH ESORT SEARCHRES WITHIN CONTEXT=SEARCH LIST-STATUS BINARY MOVE SNIPPET=FUZZY PREVIEW=FUZZY PREVIEW STATUS=SIZE SAVEDATE LITERAL+ NOTIFY QUOTA] Logged in")
            )
        }

        #[test]
        fn capability_unauthenticated_gmail() {
            assert_eq!(
                "ServerData(Capability([Auth(Plain), Auth(XOAuth2), IMAP4Rev1, SASLIR]))",
                read_response_as_debug_string("* CAPABILITY IMAP4rev1 UNSELECT IDLE NAMESPACE QUOTA ID XLIST CHILDREN X-GM-EXT-1 XYZZY SASL-IR AUTH=XOAUTH2 AUTH=PLAIN AUTH=PLAIN-CLIENTTOKEN AUTH=OAUTHBEARER AUTH=XOAUTH")
            )
        }

        #[test]
        fn capability_authenticated_gmail() {
            assert_eq!(
                "ServerData(Capability([ESearch, IMAP4Rev1, Move, UIDPlus]))",
                read_response_as_debug_string("* CAPABILITY IMAP4rev1 UNSELECT IDLE NAMESPACE QUOTA ID XLIST CHILDREN X-GM-EXT-1 UIDPLUS COMPRESS=DEFLATE ENABLE MOVE CONDSTORE ESEARCH UTF8=ACCEPT LIST-EXTENDED LIST-STATUS LITERAL- SPECIAL-USE APPENDLIMIT=35651584")
            )
        }
    }
}

mod unquote {
    use super::*;

    #[test]
    fn simple() {
        let quoted = r#""simple" rest"#;
        let (unquoted, rest) = unquote(quoted).unwrap();
        assert_eq!((unquoted, &quoted[rest..]), ("simple".to_string(), " rest"));
    }

    #[test]
    fn less_simple() {
        let quoted = r#""not \\ \"so simple" rest"#;
        let (unquoted, rest) = unquote(quoted).unwrap();
        assert_eq!(
            (unquoted, &quoted[rest..]),
            (r#"not \ "so simple"#.to_string(), " rest")
        );
    }

    #[test]
    fn starts_with_wrong_character() {
        // TODO This shouldn't work but this is an internal function and we only call it when we detect a double-quote so...
        let quoted = " oops\"";
        let (unquoted, rest) = unquote(quoted).unwrap();
        assert_eq!((unquoted, &quoted[rest..]), ("oops".to_string(), ""));
    }

    #[test]
    #[should_panic(expected = "byte index 1 is out of bounds")]
    fn empty() {
        unquote("").unwrap();
    }

    #[test]
    fn missing_closing_quote() {
        assert_eq!(
            unquote("\"foo").unwrap_err().to_string(),
            "protocol error:  str missing close quote"
        );
    }
}

mod read_resp_text {
    use super::*;

    #[test]
    fn copyuid() {
        let (code, text) = read_resp_text("[COPYUID 1613513882 3 2] UID COPY completed").unwrap();
        assert_eq!(
            code,
            ResponseCode::CopyUid(
                UidValidity::from(NonZeroU32::new(1613513882).unwrap()),
                Uid::from(NonZeroU32::new(2).unwrap())
            )
        );
        assert_eq!(text, "UID COPY completed");
    }

    // TODO should this be ProtocolError?
    #[test]
    fn missing_leading_bracket() {
        let (code, text) = read_resp_text("COPYUID 1613513882 3 2] UID COPY completed").unwrap();
        assert_eq!(code, ResponseCode::Unknown);
        assert_eq!(text, "COPYUID 1613513882 3 2] UID COPY completed");
    }
}

impl std::cmp::PartialEq for ResponseCode {
    fn eq(&self, other: &Self) -> bool {
        if std::mem::discriminant(self) != std::mem::discriminant(other) {
            return false;
        }
        match self {
            Self::Unknown => true,
            Self::CopyUid(uv, uid) => {
                if let Self::CopyUid(other_uv, other_uid) = other {
                    uv == other_uv && uid == other_uid
                } else {
                    unreachable!("already checked discriminant")
                }
            }
            _ => todo!("minimal test implementation"),
        }
    }
}
