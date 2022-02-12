//! UID set
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

#[derive(Clone, Debug)]
pub struct Set(std::collections::BTreeSet<u32>);

// TODO dedup with nmh::message::Set?  Better just to wrap sbr structures.
impl Set {
    pub fn new() -> Self {
        Self(std::collections::BTreeSet::new())
    }

    pub fn append(&mut self, mut other: Self) {
        self.0.append(&mut other.0)
    }

    pub fn insert(&mut self, msgnum: u32) -> bool {
        self.0.insert(msgnum)
    }

    pub fn contains(&self, msgnum: u32) -> bool {
        self.0.contains(&msgnum)
    }

    pub fn iter(&self) -> std::collections::btree_set::Iter<u32> {
        self.0.iter()
    }
}
