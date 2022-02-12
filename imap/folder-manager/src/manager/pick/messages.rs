//! routines for picking messages
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use managed_folders as nmf;
use nmh::message;
use nmh::Error;
use nmhimapstore::{MaybeUid, MessageCursor, MessageNumberAnd};

use super::parse_msgs;

type Result<T> = std::result::Result<T, Error>;

/// Call `func` with picked messages.
///
/// `specs` is a list of specifications according to `mh-sequence(5)`.
/// Any references to sequences therein are resolved in `sequences`, or
/// `unseen_messages` for the unseen sequence.
///
/// If `cursor` is a [nmhimapstore::MessageNumber2UidCursor], `func` also receives corresponding UIDs.
pub fn pick_messages<T: MaybeUid, C: MessageCursor<T>, F: FnMut(MessageNumberAnd<T>)>(
    specs: Vec<&str>,
    sequences: &nmf::Components,
    mut unseen_messages: message::Set,
    cursor: C,
    func: F,
) -> Result<()> {
    // 1. Convert specs to internal representation.
    let (mut specs, last_range) = convert(&specs)?;
    // 2. Resolve sequence references to message number ranges.
    let resolved = specs
        .drain(..)
        .map(|spec| resolve(spec, sequences, &mut unseen_messages))
        .collect::<Result<Vec<PickSpec<T>>>>()?;
    // 3. scan the database to resolve message number ranges to what actually exists.
    pick(func, resolved, last_range, cursor)
}

macro_rules! bad_message_list {
    ($spec:tt) => {{
        Error::new(format!("bad message list {}", $spec))
    }};
}

////////////////////////////////////////////////////////////////////////////////
// 1. Convert specs to internal representation.

#[derive(Debug)]
enum Spec<'a> {
    First(Range),
    Next(Range),
    Prev(Range),
    Sequence(&'a str),
    SequenceNext(&'a str),
    SequencePrev(&'a str),
    SequenceRange(&'a str, Range),
    Set(message::Set),
}

#[derive(Debug)]
enum Range {
    /// pick this many messages from starting point, inclusive
    Count(i32),
    /// pick the Nth message from the starting point, inclusive
    Nth(i32),
    /// pick all messages from starting point to this message, inclusive
    Message(message::Number),
}

#[derive(Debug)]
enum LastRange {
    /// pick this many messages from starting point, inclusive
    Count(i32),
    /// pick the Nth message from the starting point, inclusive
    Nth(i32),
}

fn convert_spec(spec: &str) -> Result<(&str, Option<(&str, &str)>)> {
    let mut iter = spec.match_indices(&['-', ':', '='][..]);
    if let Some((i, delimeter)) = iter.next() {
        if let Some((_, next_delimeter)) = iter.next() {
            if !(next_delimeter == "-" && (delimeter == ":" || delimeter == "=")) {
                return Err(bad_message_list!(spec));
            }
        }
        return Ok((&spec[..i], Some((delimeter, &spec[i + 1..]))));
    }
    Ok((spec, None))
}

fn convert<'a>(specs: &[&'a str]) -> Result<(Vec<Spec<'a>>, Option<LastRange>)> {
    let mut converted: Vec<Spec<'a>> = vec![];
    let mut last_range: Option<LastRange> = None;
    for spec in specs {
        match convert_spec(spec)? {
            ("all", None) => {
                converted.push(Spec::First(Range::Count(i32::MAX)));
                break;
            }
            ("first", None) => converted.push(Spec::First(Range::Count(1))),
            ("first", Some((delimeter, number))) => match number.parse() {
                Err(_) => todo!("todo {}", spec),
                Ok(msgnum) => match delimeter {
                    "-" => converted.push(Spec::First(Range::Message(msgnum))),
                    ":" => converted.push(Spec::First(Range::Count(msgnum.into()))),
                    "=" => converted.push(Spec::First(Range::Nth(msgnum.into()))),
                    _ => todo!("todo {}", spec),
                },
            },
            // Why support specifying both last:20 and last=30 at the same time?
            // TODO error rather than letting the last one win?  again, what does that complexity buy?
            ("last", None) => last_range = Some(LastRange::Count(1)),
            ("last", Some((delimeter, number))) => match number.parse::<message::Number>() {
                Err(_) => todo!("todo {}", spec),
                Ok(msgnum) => {
                    last_range = Some(match delimeter {
                        ":" => LastRange::Count(msgnum.into()),
                        "=" => LastRange::Nth(msgnum.into()),
                        _ => todo!("todo {}", spec),
                    })
                }
            },
            ("next", None) => converted.push(Spec::Next(Range::Count(1))),
            ("next", Some((delimeter, number))) => match number.parse::<message::Number>() {
                Err(_) => todo!("todo {}", spec),
                Ok(msgnum) => converted.push(Spec::Next(match delimeter {
                    ":" => Range::Count(msgnum.into()),
                    "=" => Range::Nth(msgnum.into()),
                    _ => todo!("todo {}", spec),
                })),
            },
            ("prev", None) => converted.push(Spec::Prev(Range::Count(1))),
            ("prev", Some((delimeter, number))) => match number.parse() {
                Err(_) => todo!("todo {}", spec),
                Ok(msgnum) => converted.push(Spec::Prev(match delimeter {
                    "-" => Range::Message(msgnum),
                    ":" => Range::Count(msgnum.into()),
                    "=" => Range::Nth(msgnum.into()),
                    _ => todo!("todo {}", spec),
                })),
            },
            (sequence_or_msgnum, range_opt) => converted.push(match sequence_or_msgnum.parse() {
                Err(_) => seq_range(sequence_or_msgnum, range_opt, spec)?,
                Ok(beg) => msg_range(beg, range_opt, spec)?,
            }),
        }
    }
    Ok((converted, last_range))
}

fn msg_range(n: message::Number, range: Option<(&str, &str)>, spec: &str) -> Result<Spec<'static>> {
    let mut builder = message::Set::builder();
    match range {
        None => {
            builder.insert(n.into());
        }
        Some(("-", end)) => {
            builder.insert_inclusive(n.into(), end.parse().map_err(|_| bad_message_list!(spec))?);
        }
        what => todo!("todo {:?}", what),
    }
    Ok(Spec::Set(builder.build()?))
}

fn seq_range<'a>(sequence: &'a str, range: Option<(&str, &str)>, spec: &str) -> Result<Spec<'a>> {
    Ok(match range {
        None => Spec::Sequence(sequence),
        Some(("-", _)) => todo!("bad message list {}", spec),
        Some((":", "next")) => Spec::SequenceNext(sequence),
        Some((":", "prev")) => Spec::SequencePrev(sequence),
        Some((delimeter, rest)) => {
            let n: i32 = match rest {
                "first" => 1,
                "last" => -1,
                _ => rest.parse().map_err(|_| bad_message_list!(spec))?,
            };
            let range = match delimeter {
                ":" => Range::Count(n),
                "=" => Range::Nth(n),
                _ => todo!("reachable? {:?}", spec),
            };
            Spec::SequenceRange(sequence, range)
        }
    })
}

////////////////////////////////////////////////////////////////////////////////
// 2. Resolve sequence references to message number ranges.

#[derive(Debug)]
enum AccSpec<'a> {
    /// the message::Number is the current message
    Prev(Range, message::Number),
    /// the message::Number is the current message
    SequencePrev(&'a str, message::Set, message::Number),
    /// the i32 is how many to pick from the sequence
    SequenceCount(&'a str, message::Set, i32),
    /// the i32 is the Nth message of the sequence to pick
    SequenceNth(&'a str, message::Set, i32),
}

#[derive(Debug)]
enum DirectSpec<'a> {
    First(Range),
    /// (how many to pick, current message)
    NextCount(i32, message::Number),
    /// (Nth message to pick, current message)
    NextNth(i32, message::Number),
    /// the message::Number is the current message
    SequenceNext(&'a str, message::Set, message::Number),
    SequenceRange(&'a str, message::Set, Range),
    Set(message::Set),
}

#[derive(Debug)]
enum PickSpec<'a, T: MaybeUid> {
    /// (beg, accumulating vec, spec)
    Accumulate(message::Number, Vec<MessageNumberAnd<T>>, AccSpec<'a>),
    /// (beg, spec)
    Direct(message::Number, DirectSpec<'a>),
}

impl<T: MaybeUid> PickSpec<'_, T> {
    fn beg(&self) -> message::Number {
        match self {
            Self::Accumulate(msgnum, _, _) => *msgnum,
            Self::Direct(msgnum, _) => *msgnum,
        }
    }
}

fn load_sequence(
    sequences: &nmf::Components,
    sequence: &str,
    unseen_messages: &mut message::Set,
) -> Result<message::Set> {
    if sequence == "unseen" {
        let mut set = message::Set::builder();
        set.append(unseen_messages);
        set.build()
    } else {
        parse_msgs(sequences.get(sequence).unwrap_or(""))
    }
}

/// Return (message::Set, first message::Number of Set).
/// Return Error if set is empty.
fn load_sequence_and_beg(
    sequences: &nmf::Components,
    sequence: &str,
    unseen_messages: &mut message::Set,
) -> Result<(message::Set, message::Number)> {
    let set = load_sequence(sequences, sequence, unseen_messages)?;
    let beg = set.ends.ok_or_else(|| bad_message_list!(sequence))?.0;
    Ok((set, beg))
}

fn resolve<'a, T: MaybeUid>(
    spec: Spec<'a>,
    sequences: &nmf::Components,
    unseen_messages: &mut message::Set,
) -> Result<PickSpec<'a, T>> {
    Ok(match spec {
        Spec::First(range) => PickSpec::Direct(message::Number::one(), DirectSpec::First(range)),
        Spec::Prev(range) => PickSpec::Accumulate(
            message::Number::one(),
            vec![],
            AccSpec::Prev(
                range,
                cur(sequences).ok_or_else(|| Error::new("no prev message"))?,
            ),
        ),
        Spec::Sequence(seq) => {
            let set = load_sequence(sequences, seq, unseen_messages)?;
            let (beg, _) = set.ends.ok_or_else(|| {
                // Message set is empty.
                if seq == "cur" {
                    Error::new("no cur message")
                } else {
                    bad_message_list!(seq)
                }
            })?;
            PickSpec::Direct(beg, DirectSpec::Set(set))
        }
        Spec::SequenceNext(seq) => {
            let (set, beg) = load_sequence_and_beg(sequences, seq, unseen_messages)?;
            match cur(sequences) {
                // 'foo:next' becomes 'foo:1' when no 'cur'
                None => PickSpec::Direct(beg, DirectSpec::SequenceRange(seq, set, Range::Count(1))),
                Some(cur) => PickSpec::Direct(beg, DirectSpec::SequenceNext(seq, set, cur)),
            }
        }
        Spec::SequencePrev(seq) => {
            let (set, beg) = load_sequence_and_beg(sequences, seq, unseen_messages)?;
            match cur(sequences) {
                // 'foo:prev' becomes 'foo:-1' when no 'cur'
                None => PickSpec::Accumulate(beg, vec![], AccSpec::SequenceCount(seq, set, 1)),
                Some(cur) => {
                    PickSpec::Accumulate(beg, vec![], AccSpec::SequencePrev(seq, set, cur))
                }
            }
        }
        Spec::SequenceRange(seq, range) => {
            let (set, beg) = load_sequence_and_beg(sequences, seq, unseen_messages)?;
            match range {
                Range::Count(count) if count < 0 => {
                    PickSpec::Accumulate(beg, vec![], AccSpec::SequenceCount(seq, set, -count))
                }
                Range::Nth(nth) if nth < 0 => {
                    PickSpec::Accumulate(beg, vec![], AccSpec::SequenceNth(seq, set, -nth))
                }
                _ => PickSpec::Direct(beg, DirectSpec::SequenceRange(seq, set, range)),
            }
        }
        Spec::Next(range) => match cur(sequences) {
            // 'next' becomes 'first' when no 'cur'
            None => PickSpec::Direct(message::Number::one(), DirectSpec::First(range)),
            Some(cur) => PickSpec::Direct(
                cur,
                match range {
                    Range::Count(count) => DirectSpec::NextCount(count, cur),
                    Range::Nth(nth) => DirectSpec::NextNth(nth, cur),
                    Range::Message(_) => todo!("is this even reachable?"),
                },
            ),
        },
        Spec::Set(set) => {
            let beg: message::Number = set.ends.ok_or_else(|| bad_message_list!(set))?.0;
            PickSpec::Direct(beg, DirectSpec::Set(set))
        }
    })
}

////////////////////////////////////////////////////////////////////////////////
// 3. scan the database to resolve message number ranges to what actually exists.

// TODO
// More dumb brute-forcing below.  So many opportunities for improvement after profiling.
// Better algorithm?  Single pass through the msg2uid table?
// If we have to pass twice, at least don't deserialize UID on the first pass.
// If we have to pass twice, is it faster to build a BTreeMap the first pass and read that in the
// second pass instead of going back to the table?
fn pick<T: MaybeUid, C: MessageCursor<T>, F: FnMut(MessageNumberAnd<T>)>(
    mut func: F,
    mut specs: Vec<PickSpec<'_, T>>,
    last_range: Option<LastRange>,
    mut cursor: C,
) -> Result<()> {
    let mut result = std::collections::BTreeMap::<message::Number, MessageNumberAnd<T>>::new();
    // 1. Walk cursor in reverse for last:N and last=N.
    match last_range {
        None => {}
        Some(LastRange::Count(count)) => {
            let mut item: Option<MessageNumberAnd<T>> = cursor.highest()?;
            for _ in 0..count {
                if let Some(pair) = item {
                    result.insert(pair.number, pair);
                    item = cursor.prev()?;
                } else {
                    // Fewer than `count` messages exist, so get out and we'll return what we got.
                    break;
                }
            }
        }
        Some(LastRange::Nth(nth)) => {
            let mut nth_pair = None;
            let mut item: Option<MessageNumberAnd<T>> = cursor.highest()?;
            for _ in 0..nth {
                nth_pair = Some(item.ok_or_else(|| {
                    // Fewer than `nth` messages exist, but in this case that's an error.
                    Error::new("no such message")
                })?);
                item = cursor.prev()?;
            }
            if let Some(pair) = nth_pair {
                result.insert(pair.number, pair);
            }
        }
    }
    if !specs.is_empty() {
        specs.sort_by_key(|a| a.beg());
        // 2. specs is sorted by beg so walk the cursor starting at the lowest beg.
        // Once we've handled all messages picked by a spec, remove from specs.
        let mut beg: message::Number = specs[0].beg();
        let mut item: Option<MessageNumberAnd<T>> = cursor.get(beg)?;
        while !specs.is_empty() {
            if let Some(pair) = item {
                if let Some(next_beg) = check(&mut result, pair, &mut specs)? {
                    beg = next_beg;
                    item = cursor.get(beg)?;
                } else {
                    item = cursor.next()?;
                }
            } else {
                // We've considered the last message.  Do we have unmatched specs?
                // TODO should have different error messages:
                // - message 17 doesn't exist
                // - no messages in range 17-18
                // - bad message list
                // - no messages in $folder (shouldn't even get here right?)
                // For a spec like '17' on a folder with only 16 messges in it, we need to check
                // here to see that the spec was left unhandled.  But that's only a problem for
                // some.  In fact, is it only a problem when user direclty specifies messages?
                // In any case, for now, we just
                break;
            }
        }
    }

    // TODO Just return it?  Used to try to process each pair as we picked it rather than building
    // them all up in memory, but handling all the things that go backwards (prev and last) messed
    // up that plan.  Probably I'm just missing something obvious.
    for pair in result.values() {
        func(*pair)
    }
    Ok(())
}

fn check<T: MaybeUid>(
    result: &mut std::collections::BTreeMap<message::Number, MessageNumberAnd<T>>,
    pair: MessageNumberAnd<T>,
    specs: &mut Vec<PickSpec<'_, T>>,
) -> Result<Option<message::Number>> {
    let msgnum = pair.number;
    // We only call func(pair) once, but we need to update all the specs affected.
    let mut opt_pair = Some(pair);
    let mut i = 0;
    while i < specs.len() {
        match &mut specs[i] {
            PickSpec::Accumulate(_, acc, spec) => match spec {
                AccSpec::Prev(Range::Message(n), cur) => {
                    if msgnum < *cur {
                        acc.clear();
                        acc.push(pair);
                    } else {
                        if acc.is_empty() {
                            return Err(Error::new("no prev message"));
                        }
                        let prev = acc[0];
                        if *n < prev.number {
                            return Err(Error::new(format!("bad message list prev-{}", n)));
                        }
                        if msgnum <= *n {
                            acc.push(pair);
                        }
                        if msgnum >= *n {
                            for pair in acc {
                                result.insert(pair.number, *pair);
                            }
                            specs.remove(i);
                            continue;
                        }
                    }
                }
                AccSpec::Prev(Range::Count(count), cur) => {
                    if msgnum < *cur {
                        if acc.len() == *count as usize {
                            acc.remove(0);
                        }
                        acc.push(pair);
                    } else {
                        if acc.is_empty() {
                            return Err(Error::new("no prev message"));
                        }
                        for pair in acc {
                            result.insert(pair.number, *pair);
                        }
                        specs.remove(i);
                        continue;
                    }
                }
                AccSpec::Prev(Range::Nth(nth), cur) => {
                    if msgnum < *cur {
                        if acc.len() == *nth as usize {
                            acc.remove(0);
                        }
                        acc.push(pair);
                    } else {
                        if acc.is_empty() {
                            return Err(Error::new("no prev message"));
                        }
                        result.insert(acc[0].number, acc[0]);
                        specs.remove(i);
                        continue;
                    }
                }
                AccSpec::SequencePrev(sequence, set, cur) => {
                    if msgnum < *cur && set.contains(msgnum) {
                        acc.clear();
                        acc.push(pair);
                    }
                    if msgnum >= end(set)? {
                        if acc.is_empty() {
                            return Err(Error::new(format!("no {}:prev message", sequence)));
                        }
                        result.insert(acc[0].number, acc[0]);
                        specs.remove(i);
                        continue;
                    }
                }
                AccSpec::SequenceCount(sequence, set, count) => {
                    if set.contains(msgnum) {
                        acc.push(pair);
                        if acc.len() > *count as usize {
                            acc.remove(0);
                        }
                    }
                    if msgnum >= end(set)? {
                        if acc.is_empty() {
                            return Err(Error::new(format!("no {}:prev message", sequence)));
                        }
                        for pair in acc {
                            result.insert(pair.number, *pair);
                        }
                        specs.remove(i);
                        continue;
                    }
                }
                AccSpec::SequenceNth(sequence, set, nth) => {
                    if set.contains(msgnum) {
                        acc.push(pair);
                        if acc.len() > *nth as usize {
                            acc.remove(0);
                        }
                    }
                    if msgnum >= end(set)? {
                        if acc.is_empty() {
                            return Err(Error::new(format!("no {}:prev message", sequence)));
                        }
                        result.insert(acc[0].number, acc[0]);
                        specs.remove(i);
                        continue;
                    }
                }
            },
            PickSpec::Direct(spec_beg, spec) => {
                if i == 0 {
                    // If the first spec is Direct and if its beg is > msgnum, there
                    // is no reason to continue: everything left to process is >=
                    // beg.  So jump straight to it.
                    if *spec_beg > msgnum {
                        return Ok(Some(*spec_beg));
                    }
                }
                match spec {
                    DirectSpec::First(Range::Message(n)) => {
                        if msgnum > *n {
                            specs.remove(i);
                            continue;
                        }
                        // Never need to buffer first ranges.
                        if let Some(pair) = opt_pair.take() {
                            result.insert(pair.number, pair);
                        }
                    }
                    DirectSpec::First(Range::Count(count)) => {
                        // Never need to buffer first ranges.
                        if let Some(pair) = opt_pair.take() {
                            result.insert(pair.number, pair);
                        }
                        *count -= 1;
                        if *count == 0 {
                            specs.remove(i);
                            continue;
                        }
                    }
                    DirectSpec::First(Range::Nth(nth)) => {
                        *nth -= 1;
                        if *nth == 0 {
                            // Never need to buffer first ranges.
                            if let Some(pair) = opt_pair.take() {
                                result.insert(pair.number, pair);
                            }
                            specs.remove(i);
                            continue;
                        }
                    }
                    DirectSpec::NextCount(count, cur) => {
                        if *cur < msgnum {
                            if let Some(pair) = opt_pair.take() {
                                result.insert(pair.number, pair);
                            }
                            if *count == 1 {
                                specs.remove(i);
                                continue;
                            }
                            *count -= 1
                        }
                    }
                    DirectSpec::NextNth(nth, cur) => {
                        if *cur < msgnum {
                            if *nth == 1 {
                                if let Some(pair) = opt_pair.take() {
                                    result.insert(pair.number, pair);
                                }
                                specs.remove(i);
                                continue;
                            }
                            *nth -= 1
                        }
                    }
                    DirectSpec::SequenceNext(sequence, set, cur) => {
                        if msgnum > end(set)? {
                            return Err(Error::new(format!("no {}:next message", sequence)));
                        }
                        if msgnum > *cur && set.contains(msgnum) {
                            if let Some(pair) = opt_pair.take() {
                                result.insert(pair.number, pair);
                            }
                            specs.remove(i);
                            continue;
                        }
                    }
                    DirectSpec::SequenceRange(_, set, Range::Count(count)) => {
                        if set.contains(msgnum) {
                            if let Some(pair) = opt_pair.take() {
                                result.insert(pair.number, pair);
                            }
                            *count -= 1;
                        }
                        if *count == 0 || msgnum >= end(set)? {
                            specs.remove(i);
                            continue;
                        }
                    }
                    DirectSpec::SequenceRange(_, set, Range::Nth(nth)) => {
                        if set.contains(msgnum) {
                            *nth -= 1;
                            if *nth == 0 {
                                if let Some(pair) = opt_pair.take() {
                                    result.insert(pair.number, pair);
                                }
                                specs.remove(i);
                                continue;
                            }
                        }
                        if msgnum >= end(set)? {
                            return Err(Error::new("no such message"));
                        }
                    }
                    DirectSpec::Set(set) => {
                        if set.contains(msgnum) {
                            if let Some(pair) = opt_pair.take() {
                                result.insert(pair.number, pair);
                            }
                        }
                        if msgnum >= end(set)? {
                            specs.remove(i);
                            continue;
                        }
                    }
                    DirectSpec::SequenceRange(_, _, Range::Message(_n)) => {
                        todo!("probably an oversight and shouldn't reuse Range here")
                    }
                }
            }
        }
        i += 1;
    }
    Ok(None)
}

/// Return current message number if "cur" appears in `sequences` and is a valid message number.
fn cur(sequences: &nmf::Components) -> Option<message::Number> {
    sequences
        .get("cur")
        .and_then(|as_str| as_str.trim().parse().ok())
}

fn end(set: &message::Set) -> Result<message::Number> {
    Ok(set
        .ends
        .ok_or_else(|| Error::new("internal error: picking empty message set"))?
        .1)
}
