//! message set
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

// TODO wrap sbr structures

use std::convert::TryInto as _;

use std::collections::BTreeSet;

// public as nmh::message::Set
pub mod set {
    #[derive(Clone, Debug)]
    pub struct Set {
        pub ends: Option<(crate::message::Number, crate::message::Number)>,
        pub(super) has: super::Has,
    }
}

impl set::Set {
    pub fn builder() -> Builder {
        Builder(BTreeSet::new())
    }

    pub fn all() -> Self {
        Self {
            has: Has::All,
            ends: Some((
                crate::message::Number::one(),
                i32::MAX.try_into().expect("is valid message number"),
            )),
        }
    }

    pub fn to_builder(self) -> Builder {
        match self.has {
            Has::All => todo!(),
            Has::Set(set) => Builder(set),
        }
    }

    pub fn clone_without(&self, other: &Self) -> Self {
        match &self.has {
            Has::All => todo!(),
            Has::Set(set) => match &other.has {
                Has::All => Self::new(BTreeSet::new()).expect("empty Set should be valid"),
                Has::Set(other_set) => Self::new(set.difference(other_set).cloned().collect())
                    .expect("other Set should be valid"),
            },
        }
    }

    pub fn contains(&self, msgnum: crate::message::Number) -> bool {
        match &self.has {
            Has::All => true,
            Has::Set(set) => set.contains(&msgnum.into()),
        }
    }

    pub fn is_empty(&self) -> bool {
        match &self.has {
            Has::All => false,
            Has::Set(set) => set.is_empty(),
        }
    }

    fn new(set: BTreeSet<i32>) -> Result<Self, crate::Error> {
        let ends = {
            let mut i = set.iter();
            match i.next() {
                None => None,
                Some(beg) => {
                    let (beg, end) = match i.next_back() {
                        None => (*beg, *beg),
                        Some(end) => (*beg, *end),
                    };
                    Some((beg.try_into()?, end.try_into()?))
                }
            }
        };
        Ok(Self {
            has: Has::Set(set),
            ends,
        })
    }
}

pub struct Builder(BTreeSet<i32>);

impl Builder {
    pub fn append(&mut self, other: &mut set::Set) {
        match &mut other.has {
            Has::All => todo!(),
            Has::Set(other_set) => self.0.append(other_set),
        }
    }

    pub fn insert(&mut self, msgnum: i32) -> bool {
        self.0.insert(msgnum)
    }

    /// Insert every message >= beg && <= end.
    pub fn insert_inclusive(&mut self, beg: i32, end: i32) {
        for i in beg..end + 1 {
            self.0.insert(i);
        }
    }

    pub fn remove(&mut self, msgnum: i32) -> bool {
        self.0.remove(&msgnum)
    }

    pub fn build(self) -> Result<set::Set, crate::Error> {
        set::Set::new(self.0)
    }
}

impl std::fmt::Display for set::Set {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match &self.has {
            Has::All => write!(f, "1-{}", i32::MAX),
            Has::Set(set) => {
                let mut space = "";
                let (mut beg, mut end) = (-1, -1);
                for msgnum in set.iter() {
                    if beg == -1 && end == -1 {
                        beg = *msgnum;
                    } else if *msgnum != end + 1 {
                        assert!(end > 0);
                        if beg == end {
                            write!(f, "{}{}", space, beg)?
                        } else {
                            write!(f, "{}{}-{}", space, beg, end)?
                        }
                        space = " ";
                        beg = *msgnum;
                    }
                    end = *msgnum;
                }
                if beg > 0 {
                    if beg == end {
                        write!(f, "{}{}", space, beg)
                    } else {
                        write!(f, "{}{}-{}", space, beg, end)
                    }
                } else {
                    Ok(())
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Has {
    All,
    Set(BTreeSet<i32>),
}
