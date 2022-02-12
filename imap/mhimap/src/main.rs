//! mhimap(1)
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

fn main() -> std::io::Result<()> {
    // TODO mh-style switches
    let mut args = std::env::args();
    let (context, name): (nmh::Context, String) = parse_args(&mut args);
    let profile: nmh::Profile = context.profile();
    let prefix = format!("{}-", name);
    let prefixed: nmh::profile::Prefixed = profile.prefixed(&prefix);

    let command = args.next().unwrap();
    match command.as_str() {
        "start" => {
            let mut stream: UnixStream = connect(&name, &prefixed)?;
            stream.write_all(b"len:13\nop:no\n")?;
            stream.flush()?;
            let mut response = String::new();
            stream.read_to_string(&mut response)?;
            println!("{}", response);
        }
        "noop" | "shutdown" => {
            // TODO separate shutdown; starting it up just to kill it is daft...
            let mut stream: UnixStream = connect(&name, &prefixed)?;
            if command == "shutdown" {
                stream.write_all(b"len:15\nop:quit\n")?;
            } else if command == "noop" {
                stream.write_all(b"len:13\nop:no\n")?;
            }
            let mut response = String::new();
            stream.read_to_string(&mut response)?;
            println!("{}", response);
        }
        "check" => {
            check(PathBuf::from(args.next().unwrap()), &profile, &prefixed);
        }
        _ => todo!("only check, noop, shutdown"),
    }
    Ok(())
}

fn parse_args(args: &mut std::env::Args) -> (nmh::Context, String) {
    (
        nmh::init(std::ffi::CString::new(args.next().unwrap()).unwrap()),
        args.next().unwrap(),
    )
}

fn connect(name: &str, prefixed: &nmh::profile::Prefixed) -> std::io::Result<UnixStream> {
    // 1. Try to connect to running manager.
    let socket_path = Path::new(prefixed.get_or_err("socket").unwrap());
    match UnixStream::connect(socket_path) {
        Err(e) => {
            match e.kind() {
                std::io::ErrorKind::NotFound => {}
                // 2. If not ENOENT, unlink the stale socket name.
                _ => std::fs::remove_file(&socket_path)?,
            }
            // 3. make pipe
            // 4. fork
            // TODO if $name-manager is a relative path, look in libexecdir
            let run_path = Path::new(prefixed.get_or_err("manager").unwrap());
            // 5.child. folder-manager; prints to stdout if successfully listening
            let command = std::process::Command::new(run_path)
                .arg(name)
                .stdout(std::process::Stdio::piped())
                .spawn()?;
            let mut stdout: std::process::ChildStdout = command.stdout.unwrap();
            // 5.parent read from pipe to child
            // 6.parent if error, die
            let mut buf = [0_u8; 1];
            if stdout.read(&mut buf)? != 1 {
                todo!("imap-folder-manager didn't report ready")
            }
            // 7.parent else, time to connect again!  this time, die if error
            UnixStream::connect(socket_path)
        }
        ok => ok,
    }
}

fn check(folder_path: PathBuf, profile: &nmh::Profile, prefixed: &nmh::profile::Prefixed) {
    assert!(folder_path.is_relative());

    let db_path = Path::new(prefixed.get("db").unwrap().trim()).to_path_buf();
    let fpm = nmhimapstore::FolderPathMapper::new(
        Path::new(profile.get("Path").unwrap().trim()).to_path_buf(),
        db_path,
    );
    nmhimapstore::check(&nmh::folder::Name::from_utf8(folder_path).unwrap(), fpm).unwrap()
}
