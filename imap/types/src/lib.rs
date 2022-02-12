//! common IMAP types
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

pub mod uid;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Uid(std::num::NonZeroU32);

impl std::fmt::Display for Uid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<std::num::NonZeroU32> for Uid {
    fn from(n: std::num::NonZeroU32) -> Self {
        Self(n)
    }
}

impl From<Uid> for u32 {
    fn from(uid: Uid) -> Self {
        uid.0.get()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UidValidity(std::num::NonZeroU32);

impl std::fmt::Display for UidValidity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<std::num::NonZeroU32> for UidValidity {
    fn from(n: std::num::NonZeroU32) -> Self {
        Self(n)
    }
}
