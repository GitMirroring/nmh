use super::*;

#[test]
fn zero_components() {
    assert_eq!(
        "len:15        \n",
        std::str::from_utf8(&write(&Message::from(&[][..])))
            .unwrap()
            .to_owned()
    );
}

#[test]
fn one_component() {
    assert_eq!(
        "len:21        \nmsg:1\n",
        std::str::from_utf8(&write(&Message::from(&[("msg", "1")][..])))
            .unwrap()
            .to_owned()
    );
}

#[test]
fn two_components() {
    assert_eq!(
        "len:48        \nstatus:NOTOK\nerror:error message\n",
        std::str::from_utf8(&write(&Message::from(
            &[("status", "NOTOK"), ("error", "error message")][..]
        )))
        .unwrap()
        .to_owned()
    );
}

#[test]
fn four_components() {
    assert_eq!(
        "len:56        \nstatus:INC_FOLDER\nfolder:\nmsg:1\nunseen:1\n",
        std::str::from_utf8(&write(&Message::from(
            &[
                ("status", "INC_FOLDER"),
                ("folder", ""),
                ("msg", "1"),
                ("unseen", "1"),
            ][..]
        )))
        .unwrap()
        .to_owned()
    );
}
