//! hacks with no obvious home (just [split] for now)
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

// TODO other splits have this problem too; generalize
/// `"".split(' ')` returns [""] lol wut (ノಠ益ಠ)ノ彡┻━┻
/// ```
/// let empty = "";
/// assert_eq!(vec![""], empty.split(' ').collect::<Vec<&str>>());
///
/// // ( ͡° ͜ ʖ ͡°)
/// let expected_split: Vec<&str> = vec![];
/// assert_eq!(expected_split, nmh::hacks::split(empty).collect::<Vec<&str>>());
/// ```
pub fn split<'a>(s: &'a str) -> Box<dyn std::iter::Iterator<Item = &str> + 'a> {
    if s.is_empty() {
        Box::new(std::iter::empty())
    } else {
        Box::new(s.split(' '))
    }
}
