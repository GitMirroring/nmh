//! [Error] type for all nmh crates
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::convert::TryFrom as _;

use crate::str::{NString, NStringWithFree, OrString};

/// [std::error::Error] that supports three kinds of error:
/// - [Error::new] - a direct, base `Error` containing only an error message
/// - [Error::wrap] - a wrapper around any other `Error` without additional information
/// - [Error::describe] - a wrapper around any other `Error` with a description prefixed to the wrapped error's message
///
/// See below for examples and details on the debug and display formats of each kind.
#[derive(Debug)]
pub struct Error(Kind);

#[derive(Debug)]
enum Kind {
    Direct(OrString),
    Wrapper(Box<dyn std::error::Error>),
    Described(String, Box<dyn std::error::Error>),
}

impl Error {
    /// ```
    /// assert_eq!("direct error", format!("{}", nmh::Error::new("direct error")));
    /// assert_eq!(
    ///     "Error(Direct(String(\"direct error\")))",
    ///     format!("{:?}", nmh::Error::new("direct error"))
    /// );
    /// ```
    pub fn new<T: Into<OrString>>(message: T) -> Self {
        Self(Kind::Direct(message.into()))
    }

    /// ```
    /// let error = "one".parse::<i32>().unwrap_err();
    /// assert_eq!(
    ///     "invalid digit found in string",
    ///     format!("{}", nmh::Error::wrap(error.clone()))
    /// );
    /// assert_eq!(
    ///     "Error(Wrapper(ParseIntError { kind: InvalidDigit }))",
    ///     format!("{:?}", nmh::Error::wrap(error.clone()))
    /// );
    /// ```
    pub fn wrap<E: 'static + std::error::Error>(e: E) -> Self {
        Self(Kind::Wrapper(Box::new(e)))
    }

    /// ```
    /// let error = "one".parse::<i32>().unwrap_err();
    /// assert_eq!(
    ///     "parse(one):  invalid digit found in string",
    ///     format!(
    ///         "{}",
    ///         nmh::Error::describe(error.clone(), format_args!("parse(one)"))
    ///     )
    /// );
    /// assert_eq!(
    ///     "Error(Described(\"parse(one):  invalid digit found in string\", ParseIntError { kind: InvalidDigit }))",
    ///     format!(
    ///         "{:?}",
    ///         nmh::Error::describe(error.clone(), format_args!("parse(one)"))
    ///     )
    /// );
    /// ```
    pub fn describe<E: 'static + std::error::Error>(e: E, fmt: std::fmt::Arguments) -> Self {
        Self(Kind::Described(format!("{}:  {}", fmt, e), Box::new(e)))
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Kind::Direct(message) => message.fmt(f),
            Kind::Wrapper(source) => source.fmt(f),
            Kind::Described(description, _) => description.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.0 {
            Kind::Direct(_) => None,
            Kind::Wrapper(source) => Some(source.as_ref()),
            Kind::Described(_, source) => Some(source.as_ref()),
        }
    }
}

mod convert {
    use super::*;

    impl From<std::ffi::NulError> for Error {
        fn from(e: std::ffi::NulError) -> Self {
            Self::wrap(e)
        }
    }

    impl From<std::num::TryFromIntError> for Error {
        fn from(e: std::num::TryFromIntError) -> Self {
            Self::wrap(e)
        }
    }

    impl From<std::str::Utf8Error> for Error {
        fn from(e: std::str::Utf8Error) -> Self {
            Self::wrap(e)
        }
    }

    impl From<NString> for Error {
        fn from(ns: NString) -> Self {
            Self(Kind::Direct(OrString::N(ns)))
        }
    }

    impl From<NStringWithFree> for Error {
        fn from(s: NStringWithFree) -> Self {
            // TODO Expand OrString rather than copying.
            match String::try_from(s) {
                Err(e) => e,
                Ok(s) => Self::new(s),
            }
        }
    }

    impl From<Error> for String {
        fn from(e: Error) -> String {
            e.to_string()
        }
    }
}
