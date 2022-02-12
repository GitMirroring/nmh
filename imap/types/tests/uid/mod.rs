mod uid {
    #[test]
    fn option_no_overhead() {
        assert_eq!(
            std::mem::size_of::<u32>(),
            std::mem::size_of::<Option<nmhimaptypes::Uid>>()
        );
    }
}

mod uid_validity {
    #[test]
    fn option_no_overhead() {
        assert_eq!(
            std::mem::size_of::<u32>(),
            std::mem::size_of::<Option<nmhimaptypes::UidValidity>>()
        );
    }
}
