//! And so it begins.
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

mod cf;
mod error;
mod io;
mod logging;
mod mailbox_rule;
mod regex;
mod run;

// pub just to hush cargo doc ¯\_(ツ)_/¯
pub mod imap;
pub mod manager;

fn main() {
    if std::mem::size_of::<i32>() != std::mem::size_of::<std::os::raw::c_int>() {
        todo!("i32 != c_int not yet supported");
    }

    // Create a new session and close stdin.
    match unsafe { libc::fork() } {
        -1 => todo!(),
        0 => {}
        _ => std::process::exit(0),
    }
    unsafe {
        libc::setsid();
        if let Err(e) = io::redirect_to(0, std::path::Path::new("/dev/null")) {
            eprintln!("{}", e);
            std::process::exit(2);
        }
    }
    // Leaving stderr open until we have accepted a connection through which we can instead report errors.
    // Leaving stdout open so we can tell the calling program we're listening.

    let (context, name) = parse_args(std::env::args());
    if let Err(e) = run::configure_and_run(&context, name) {
        eprintln!("{}", e);
        std::process::exit(2)
    }
}

fn parse_args(mut args: std::env::Args) -> (nmh::Context, String) {
    (
        nmh::init(std::ffi::CString::new(args.next().unwrap()).unwrap()),
        args.next().unwrap(),
    )
}
