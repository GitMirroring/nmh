//! folder manager protocol [Message]
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use crate::Components;

#[derive(Debug, PartialEq, Eq)]
pub struct Message<'a>(Components<'a>);

impl<'a> Message<'a> {
    pub fn new() -> Self {
        Self(Components::new())
    }

    pub fn push(&mut self, component: (&'a str, &'a str)) {
        self.0.push(component)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name)
    }

    pub fn iter(&self) -> std::slice::Iter<(&str, &str)> {
        self.0.iter()
    }
}

impl Default for Message<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> From<&[(&'a str, &'a str)]> for Message<'a> {
    fn from(components: &[(&'a str, &'a str)]) -> Self {
        let mut m = Self::new();
        for c in components {
            m.push(*c);
        }
        m
    }
}

impl<'a> From<Components<'a>> for Message<'a> {
    fn from(components: Components<'a>) -> Self {
        Self(components)
    }
}
