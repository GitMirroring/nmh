//! message types
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use std::num::NonZeroI32;

pub mod set;
pub use set::set::Set;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Number(NonZeroI32);

impl Number {
    pub fn one() -> Self {
        Self(NonZeroI32::new(1).expect("1 is not 0"))
    }

    pub fn increment(&mut self) {
        self.0 = NonZeroI32::new(self.0.get() + 1).expect("non-zero + 1 is not 0");
    }
}

impl std::fmt::Display for Number {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

mod convert {
    use super::*;

    impl From<NonZeroI32> for Number {
        fn from(n: NonZeroI32) -> Self {
            Self(n)
        }
    }

    impl From<Number> for i32 {
        fn from(n: Number) -> i32 {
            n.0.get()
        }
    }

    // TODO switch to TryFrom<i32> for all the cases where we don't already have NonZeroI32
    impl From<Number> for NonZeroI32 {
        fn from(n: Number) -> NonZeroI32 {
            n.0
        }
    }

    impl std::convert::TryFrom<i32> for Number {
        type Error = crate::Error;
        fn try_from(value: i32) -> Result<Self, Self::Error> {
            Ok(Self::from(
                NonZeroI32::new(value)
                    .ok_or_else(|| crate::Error::new(format!("message number <= 0:  {}", value)))
                    .unwrap(),
            ))
        }
    }

    impl std::str::FromStr for Number {
        type Err = crate::Error;
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            let n: NonZeroI32 = s
                .parse()
                .map_err(|e| crate::Error::describe(e, format_args!("message number")))?;
            if n.get() < 0 {
                Err(crate::Error::new(format!("illegal message number {}", n)))
            } else {
                Ok(Number::from(n))
            }
        }
    }
}
