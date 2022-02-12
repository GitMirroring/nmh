//! routines for configuring and running the IMAP folder manager
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use managed_folders as nmf;

use crate::cf;
use crate::imap;
use crate::logging;
use crate::manager::Manager;

pub fn configure_and_run(context: &nmh::Context, name: String) -> Result<(), String> {
    let profile = context.profile();
    let prefix = format!("{}-", name);
    let prefixed = profile.prefixed(&prefix);
    let mut message_buffer = vec![0; 8192];
    match configure(&mut message_buffer, context, &profile, name, &prefixed)? {
        None => Ok(()),
        Some((listener, manager)) => run(listener, &mut message_buffer, manager),
    }
}

fn configure(
    message_buffer: &mut [u8],
    context: &nmh::Context,
    profile: &nmh::Profile,
    name: String,
    prefixed: &nmh::profile::Prefixed,
) -> Result<Option<(std::os::unix::net::UnixListener, Manager)>, String> {
    // Install logging as soon as possible.
    logging::install(prefixed)?;

    // Fully process configuration before attempting any work.
    let init = cf::Init::new(prefixed)?;
    let cf = cf::Manager::new(prefixed)?;

    std::fs::create_dir_all(&cf.db_path)
        .map_err(|e| format!("{}:  {}", cf.db_path.display(), e))?;

    // As soon as possible, we bind the listening socket and tell the calling nmh we are ready.
    let listener = std::os::unix::net::UnixListener::bind(init.socket_path)
        .map_err(|e| format!("{}:  {}", init.socket_path.display(), e))?;
    // Tell caller that we are ready.
    if unsafe {
        let lf = '\n';
        libc::write(1, &lf as *const char as *const libc::c_void, 1)
    } < 0
    {
        return Err(format!(
            "write(1, \"\\n\", 1):  {}",
            std::io::Error::last_os_error()
        ));
    }
    crate::io::redirect_to(1, std::path::Path::new("/dev/null"))?;

    let (stream, _sockaddr) = listener.accept().map_err(log_and_convert)?;

    // Now that we're listening, we have a place to send errors, so setup the stderr log.
    logging::redirect_stderr_to(cf.db_path.join("stderr"))?;

    let mail_path: &std::path::Path = profile.path()?;
    match make_manager(context, name, cf, init, mail_path) {
        Err(e) => {
            nmf::close_with_error(stream, &e).map_err(log_and_convert)?;
            Err(e)
        }
        Ok(manager) => match handle(message_buffer, stream, manager)? {
            None => Ok(None),
            Some(manager) => Ok(Some((listener, manager))),
        },
    }
}

fn make_manager(
    context: &nmh::Context,
    name: String,
    cf: cf::Manager,
    init: cf::Init,
    mail_path: &std::path::Path,
) -> Result<Manager, String> {
    Ok(Manager::new(
        crate::manager::FolderMailboxMapper::new(name, cf.mailbox_root.to_string()),
        nmhimapstore::FolderPathMapper::new(mail_path.to_path_buf(), cf.db_path.to_path_buf()),
        imap::auth::login(context, init.auth).map_err(log_and_convert)?,
        cf,
    ))
}

fn run(
    listener: std::os::unix::net::UnixListener,
    message_buffer: &mut [u8],
    mut manager: Manager,
) -> Result<(), String> {
    loop {
        let (stream, _sockaddr) = listener.accept().map_err(log_and_convert)?;
        match handle(message_buffer, stream, manager)? {
            None => return Ok(()),
            Some(m) => manager = m,
        }
        // TODO actually i'm pretty sure that hang was my bug which i fixed
        // TODO m_getfld2 hangs :(
        // temporary hack is to reconnect for every command
    }
}

fn handle(
    message_buffer: &mut [u8],
    stream: std::os::unix::net::UnixStream,
    manager: Manager,
) -> Result<Option<Manager>, String> {
    let reader = nmf::FolderManagerProtocol::new(stream);
    let (message, reader): (nmf::Message, nmf::FolderManagerProtocol) = reader
        .read_message(message_buffer)
        .map_err(|e| e.to_string())?;
    let command = reader.read_command(&message).map_err(|e| e.to_string())?;
    Ok(match command {
        nmf::Command::Quit => None,
        _ => {
            let (new_manager, reader) = manager.run(command)?;
            reader.close().map_err(log_and_convert)?;
            Some(new_manager)
        }
    })
}

fn log_and_convert<T: std::error::Error>(e: T) -> String {
    logging::error(&e);
    e.to_string()
}
