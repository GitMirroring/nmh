use nmh::message::Set;

mod display {
    use super::*;

    #[test]
    fn one() {
        let mut set = Set::builder();
        set.insert(1);
        assert_eq!("1", &format!("{}", set.build().unwrap()))
    }

    #[test]
    fn some() {
        let mut set = Set::builder();
        set.insert(1);
        set.insert(2);
        set.insert(3);
        set.insert(10);
        set.insert(15);
        set.insert(16);
        set.insert(17);
        assert_eq!("1-3 10 15-17", &format!("{}", set.build().unwrap()))
    }

    #[test]
    fn all() {
        assert_eq!("1-2147483647", &format!("{}", Set::all()))
    }
}

mod all {
    use super::*;

    #[test]
    fn clone_without() {
        let mut some = Set::builder();
        some.insert(1);
        assert!(some.build().unwrap().clone_without(&Set::all()).is_empty())
    }

    #[test]
    fn is_empty() {
        assert!(!Set::all().is_empty())
    }
}
