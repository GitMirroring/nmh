use managed_folders::{parse_components, Message};

#[test]
fn simple_error() {
    let mut m = Message::new();
    m.push(("status", "NOTOK"));
    m.push(("error", "error message"));
    assert_eq!(
        &m,
        &Message::from(parse_components("status:NOTOK\nerror:error message\n").unwrap())
    );
}
