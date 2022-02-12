#[test]
fn option_no_overhead() {
    assert_eq!(
        std::mem::size_of::<i32>(),
        std::mem::size_of::<Option<nmh::message::Number>>()
    );
}

#[test]
fn max() {
    let _ = nmh::message::Number::from(std::num::NonZeroI32::new(i32::MAX).unwrap());
}

#[test]
#[should_panic(expected = "attempt to add with overflow")]
fn increment_max() {
    let mut n = nmh::message::Number::from(std::num::NonZeroI32::new(i32::MAX).unwrap());
    n.increment();
}

#[test]
fn clone() {
    let n = nmh::message::Number::one();
    assert_eq!(n, n.clone());
}

#[test]
fn display() {
    assert_eq!("1", format!("{}", nmh::message::Number::one()));
}

#[test]
fn debug() {
    assert_eq!("Number(1)", format!("{:?}", nmh::message::Number::one()));
}

#[test]
fn eq() {
    let a = nmh::message::Number::one();
    let b = nmh::message::Number::from(std::num::NonZeroI32::new(2).unwrap());
    assert!(a == a);
    assert!(a != b);
    assert!(a == a);
    assert!(a != b);
}

mod set;
