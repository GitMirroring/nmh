//! folder types
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::path::{Path, PathBuf};

use crate::{Error, Result};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Name(PathBuf);

impl Name {
    /// Construct from a [PathBuf] which MUST be a relative path encoded in UTF-8, else return [Error].
    pub fn from_utf8(name: PathBuf) -> Result<Self> {
        if name.is_absolute() {
            Err(Error::new(format!(
                "{}: folder name must be relative",
                name.display()
            )))
        } else {
            name.to_str()
                .ok_or_else(|| Error::new("folder name must be in UTF-8"))?;
            Ok(Self(name))
        }
    }

    pub fn as_path(&self) -> &Path {
        self.0.as_path()
    }

    pub fn to_str(&self) -> &str {
        self.0.to_str().expect("checked in constructor")
    }
}

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.display().fmt(f)
    }
}
