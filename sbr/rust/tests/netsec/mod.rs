use std::error::Error;
use std::ffi::{CString, NulError};

use nmh::Netsec;

mod builder {
    use super::*;

    #[test]
    fn timeout_out_of_range() {
        let e = Netsec::builder()
            .timeout(std::time::Duration::from_secs(u64::MAX))
            .expect_err("need error");
        let source = e.source().expect(&format!("need source in {:?}", e));
        assert!(
            (*source)
                .downcast_ref::<std::num::TryFromIntError>()
                .is_some(),
            "need TryFromIntError:  {:?}",
            e
        )
    }

    #[test]
    fn userid_with_nulls() {
        let e = Netsec::builder()
            .host(&CString::new("a hostname").unwrap())
            .sasl_userid("oh\0null")
            .expect_err("need error");
        let source = e.source().expect(&format!("need source in {:?}", e));
        assert_eq!(
            2,
            (*source)
                .downcast_ref::<NulError>()
                .expect(&format!("need NulError:  {:?}", source))
                .nul_position()
        )
    }

    #[test]
    fn sasl_service_with_nulls() {
        let e = Netsec::builder()
            .host(&CString::new("a hostname").unwrap())
            .sasl_service("oh\0null")
            .expect_err("need error");
        let source = e.source().expect(&format!("need source in {:?}", e));
        assert_eq!(
            2,
            (*source)
                .downcast_ref::<NulError>()
                .expect(&format!("need NulError:  {:?}", source))
                .nul_position()
        )
    }

    #[test]
    fn user_preferred_sasl_mechanism_with_nulls() {
        let e = Netsec::builder()
            .host(&CString::new("a hostname").unwrap())
            .sasl_prefer_mechanism("oh\0null")
            .expect_err("need error");
        let source = e.source().expect(&format!("need source in {:?}", e));
        assert_eq!(
            2,
            (*source)
                .downcast_ref::<NulError>()
                .expect(&format!("need NulError:  {:?}", source))
                .nul_position()
        )
    }
}
