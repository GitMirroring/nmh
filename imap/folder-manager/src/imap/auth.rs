//! routines for authenticating to IMAP server
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use nmh::{netsec, Error, Netsec};

use crate::cf;
use crate::imap::protocol::{
    read_greeting, read_response, Capabilities, Greeting, ReadResult, Response, ResponseCode,
    ServerData, Status,
};
use crate::imap::{Capability, Session};

type Result<T> = std::result::Result<T, Error>;

// TODO Instead have Netsec and netsec::Authenticator implement a trait?
macro_rules! maybe_read_capabilities_response {
    ($name:expr, $netsec:expr) => {{
        let mut capabilities = None;
        loop {
            let response: &str = $netsec.read_line()?;
            match read_response(response)? {
                ReadResult::Response(response) => match response {
                    Response::ServerData(ServerData::Capability(c)) => capabilities = Some(c),
                    Response::TaggedStatus(_, status) => match status {
                        Status::Ok(code) => {
                            if let ResponseCode::Capability(c) = code {
                                capabilities = Some(c)
                            }
                            break;
                        }
                        other => todo!("only handling OK: {:?}", other),
                    },
                    _ => {}
                },
                _ => todo!("unexpected response to {}: {}", $name, response),
            }
        }
        capabilities
    }};
}
macro_rules! request_capabilities_if_none {
    ($opt_capabilities:expr, $netsec:expr) => {
        if let Some(capabilities) = $opt_capabilities {
            capabilities
        } else {
            $netsec.write_and_flush(b"1 CAPABILITY\r\n")?;
            maybe_read_capabilities_response!("CAPABILITY", $netsec)
                .ok_or_else(|| Error::new("server claims no capabilities"))?
        }
    };
}

// TODO allow config to override capabilities in case of broken server?
pub fn login(context: &nmh::Context, auth_type: cf::Auth) -> Result<Session> {
    let (mut netsec, opt_capabilities) = match auth_type {
        cf::Auth::PREAUTH(builder, connector) => preauth(builder, connector)?,
        cf::Auth::SASL(builder, tls, connector) => sasl(context, builder, tls, connector)?,
    };
    let capabilities = request_capabilities_if_none!(opt_capabilities, &mut netsec);
    Session::new(netsec, capabilities)
}

fn preauth(
    builder: netsec::Builder,
    connector: nmh::client::Connector,
) -> Result<(Netsec, Option<Capabilities>)> {
    let mut netsec: Netsec = builder.connect(connector)?.skip_tls().skip_sasl();
    let capabilities;
    let greeting: &mut str = netsec.read_line()?;
    match read_greeting(greeting)? {
        Greeting::PreAuth(code) => match code {
            ResponseCode::Capability(c) => capabilities = Some(c),
            _ => capabilities = None,
        },
        _ => todo!("PREAUTH requested but server greeting is {}", greeting),
    }
    Ok((netsec, capabilities))
}

fn sasl(
    context: &nmh::Context,
    mut builder: netsec::Builder,
    tls: crate::cf::TLS,
    connector: nmh::client::Connector,
) -> Result<(Netsec, Option<Capabilities>)> {
    let unauthenticated_capabilities;
    let mut netsec_auth: netsec::sasl::Authenticator = match tls {
        cf::TLS::Explicit | cf::TLS::ExplicitYolo => {
            if let cf::TLS::ExplicitYolo = tls {
                builder = builder.skip_certificate_checks()
            }
            let mut nc: netsec::tls::Connector = builder.connect(connector)?;
            let pre_tls_capabilities =
                request_capabilities_if_none!(read_ok_greeting(nc.read_line()?)?, &mut nc);
            if !pre_tls_capabilities.has(Capability::StartTLS) {
                return Err(Error::new("server doesn't offer STARTTLS"));
            }
            nc.write_and_flush(b"1 STARTTLS\r\n")?;
            unauthenticated_capabilities = maybe_read_capabilities_response!("STARTTLS", nc);
            nc.negotiate_tls()?
        }
        cf::TLS::Implicit | cf::TLS::Yolo => {
            if let cf::TLS::Yolo = tls {
                builder = builder.skip_certificate_checks()
            }
            let mut netsec_auth: netsec::sasl::Authenticator =
                builder.connect(connector)?.negotiate_tls()?;
            unauthenticated_capabilities = read_ok_greeting(netsec_auth.read_line()?)?;
            netsec_auth
        }
        cf::TLS::Nah => {
            let mut netsec_auth: netsec::sasl::Authenticator =
                builder.connect(connector)?.skip_tls();
            unauthenticated_capabilities = read_ok_greeting(netsec_auth.read_line()?)?;
            netsec_auth
        }
    };
    let unauthenticated_capabilities =
        request_capabilities_if_none!(unauthenticated_capabilities, &mut netsec_auth);
    if !unauthenticated_capabilities.has(Capability::SASLIR) {
        return Err(Error::new(
            "server doesn't offer SASL-IR; let us know and we'll support this configuration",
        ));
    }
    let mut callback = Callback(None);
    let netsec = netsec_auth
        .server_supported_sasl_mechanisms(unauthenticated_capabilities.iter().filter_map(|cap| {
            match cap {
                Capability::Auth(mech) => Some(*mech),
                _ => None,
            }
        }))
        .negotiate_sasl(context, &mut callback)?;
    Ok((netsec, callback.0))
}

struct Callback(Option<Capabilities>);

impl netsec::sasl::Callback<Error> for Callback {
    fn start(
        &mut self,
        netsec: &mut Netsec,
        selected_mechanism: &str,
        initial_client_response: &[u8],
    ) -> netsec::sasl::Result<(), Error> {
        if initial_client_response.is_empty() {
            todo!("empty sasl start initial_client_response not implemented")
        }
        let b64data: nmh::str::NString = nmh::base64::encode_raw(initial_client_response);
        // TODO does anything NOT have SASL-IR capability?  https://www.imapwiki.org/Specs says maybe Courier
        Ok(netsec.write_with_base64_at_offset_then_crlf_then_flush(
            &format!("1 AUTHENTICATE {} {}\r\n", selected_mechanism, b64data),
            // TODO 16 is len("1 AUTHENTICATE ")
            16 + selected_mechanism.len() as std::os::raw::c_int,
        )?)
    }

    fn read(&mut self, _: &mut Netsec) -> netsec::sasl::Result<Vec<u8>, Error> {
        todo!("NETSEC_SASL_READ")
    }

    fn write(&mut self, _netsec: &mut Netsec, _message: &[u8]) -> netsec::sasl::Result<(), Error> {
        todo!("NETSEC_SASL_WRITE")
        // if !message.is_empty() {
        //     todo!("NETSEC_SASL_WRITE");
        // }
        // netsec.write(b"\r\n")?;
        // Ok(netsec.flush()?)
    }

    fn finish(&mut self, netsec: &mut Netsec) -> netsec::sasl::Result<(), Error> {
        self.0 = maybe_read_capabilities_response!("AUTHENTICATE", netsec);
        Ok(())
    }

    fn cancel(&mut self) -> netsec::sasl::Result<(), Error> {
        todo!("NETSEC_SASL_CANCEL not implemented")
    }
}

fn read_ok_greeting(greeting: &mut str) -> Result<Option<Capabilities>> {
    Ok(match read_greeting(greeting)? {
        Greeting::Ok(code) => match code {
            ResponseCode::Capability(capabilities) => Some(capabilities),
            _ => None,
        },
        _ => todo!("unexpected greeting {}", greeting),
    })
}
