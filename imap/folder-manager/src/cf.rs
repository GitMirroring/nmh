// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::path::{Path, PathBuf};

use nmh::{netsec, profile, Netsec};

use crate::mailbox_rule::MailboxRules;
use crate::regex::Regex;

/// Short-lived configuration only needed for startup.
pub struct Init<'a> {
    pub socket_path: &'a Path,
    pub auth: Auth,
}

impl<'a> Init<'a> {
    pub fn new(prefixed: &'a profile::Prefixed) -> Result<Self, String> {
        Ok(Self {
            socket_path: socket_path(prefixed.get_or_err("socket")?)?,
            auth: Auth::new(prefixed)?,
        })
    }
}

/// [crate::manager::Manager]'s configuration.
#[derive(Debug)]
pub struct Manager {
    pub db_path: PathBuf,
    pub mailbox_root: String,
    pub max_fetch_messages_in_flight: std::num::NonZeroUsize,
    pub rules: crate::mailbox_rule::MailboxRules,
}

impl Manager {
    pub fn new(prefixed: &profile::Prefixed) -> Result<Self, String> {
        Ok(Self {
            db_path: Path::new(prefixed.get_or_err("db")?).to_owned(),
            mailbox_root: prefixed.get("mailbox-root").unwrap_or("").trim().to_owned(),
            // TODO Reasonable defaults?  Or make the user pick?
            max_fetch_messages_in_flight: match prefixed.get("max-fetch-messages-in-flight") {
                Some(s) => s.trim().parse::<std::num::NonZeroUsize>().map_err(|_| {
                    "{}-max-fetch-messages-in-flight must be non-zero unsigned 32-bit integer"
                })?,
                None => std::num::NonZeroUsize::new(100).expect("100 is non-zero"),
            },
            rules: mailbox_rules(prefixed.iter()),
        })
    }
}

pub enum Auth {
    PREAUTH(netsec::Builder, nmh::client::Connector),
    SASL(netsec::Builder, TLS, nmh::client::Connector),
}

impl Auth {
    pub fn new(prefixed: &profile::Prefixed) -> Result<Self, String> {
        let connector = nmh::client::Connector::new()
            .server(prefixed.get_or_err("host")?)?
            .service(prefixed.get_or_err("port")?)?;
        let tls_type: TLS = prefixed.get_or_err("tls")?.parse()?;
        let auth_type = prefixed.get_or_err("auth")?.trim();
        Ok(match auth_type {
            "PREAUTH" => {
                match tls_type {
                    TLS::Nah => {}
                    _ => todo!("PREAUTH only implemented for tests; good enough?"),
                }
                Self::PREAUTH(Netsec::builder().snoop(), connector)
            }
            "SASL" => Self::SASL(
                {
                    let mut builder = Netsec::builder();
                    if let Some(oauth_service) = prefixed.get("authservice") {
                        builder.sasl_oauth_service(oauth_service.trim())?
                    }
                    if let Some(mech) = prefixed.get("saslmech") {
                        builder.sasl_prefer_mechanism(mech.trim())?
                    }
                    builder
                        .sasl_service("imap")?
                        .sasl_userid(prefixed.get_or_err("user")?)?
                        .host(connector.get_server())
                        // TODO Can we change snoop live?  e.g. 'inc -snoop' includes 'snoop:1' in
                        //  the inc request to the folder manager and we turn snoop on and then
                        //  back off?  Needs to be configurable one way or another...
                        //.snoop()
                },
                tls_type,
                connector,
            ),
            _ => todo!("unknown auth parameter: {}", auth_type),
        })
    }
}

pub enum TLS {
    Explicit,
    Implicit,
    Nah,
    Yolo,
    // TODO skipping certificate verification is orthogonal to explicit vs. implicit
    ExplicitYolo,
}

impl std::str::FromStr for TLS {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "explicit" => Ok(Self::Explicit),
            "implicit" => Ok(Self::Implicit),
            "don't protect my data i know what i'm doing" => Ok(Self::Nah),
            "implicit but don't verify the cert i already did out of band" => Ok(Self::Yolo),
            "explicit but don't verify the cert i already did out of band" => {
                Ok(Self::ExplicitYolo)
            }
            _ => Err(format!("unknown TLS configuration {}", s)),
        }
    }
}

fn socket_path(s: &str) -> Result<&Path, String> {
    // TODO(rust-lang#62061): const std::mem::zeroed
    let sun: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    let len = sun.sun_path.len() - 1;
    if s.len() > len {
        Err(format!("socket path {} > system limit of {} bytes", s, len))
    } else {
        Ok(Path::new(s))
    }
}

fn mailbox_rules(iter: profile::PrefixedIterator) -> MailboxRules {
    let mut rules = MailboxRules::new();
    for (key, value) in iter {
        if key == "mailbox-include" {
            rules.include(Regex::compile(value))
        }
        if key == "mailbox-exclude" {
            rules.exclude(Regex::compile(value))
        }
    }
    rules
}
