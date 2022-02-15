//! IMAP protocol handling used by the high-level [crate::imap::Session].
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use log::{debug, trace, warn};

use nmh::Error;
use nmhimaptypes::{uid, Uid, UidValidity};

use crate::imap::Capability;

mod response;
pub use response::{Capabilities, Fetch, Greeting, Response, ResponseCode, ServerData, Status};

// greeting        = "*" SP ("OK" / "PREAUTH" / "BYE" SP resp-text) CRLF
pub fn read_greeting(line: &mut str) -> Result<Greeting> {
    trace!("read_greeting({})", line);
    // TODO de-duplicate with read_response / read_untagged
    let (first_word, index_of_rest): (&str, usize) = {
        let first_space: usize = line
            .find(' ')
            .ok_or_else(|| Error::new("protocol error:  no space in response"))?;
        (&line[..first_space], first_space + 1)
    };
    match first_word {
        "*" => {}
        _ => {
            return Err(Error::new(format!(
                "protocol error:  no leading * in {}",
                line
            )))
        }
    }
    let mut index = line[index_of_rest..]
        .find(' ')
        .ok_or_else(|| Error::new("protocol error:  resp-text missing from resp-cond-auth"))?;
    index += index_of_rest;
    line[index_of_rest..index].make_ascii_uppercase();
    let word = &line[index_of_rest..index];
    let code: ResponseCode = read_resp_text(&line[index + 1..])?.0;
    match word {
        "OK" => Ok(Greeting::Ok(code)),
        "PREAUTH" => Ok(Greeting::PreAuth(code)),
        "BYE" => todo!("BYE in greeting"),
        _ => todo!("protocol error:  unexpected greeting {} in {}", word, line),
    }
}

pub fn read_response(line: &str) -> Result<ReadResult> {
    let (first_word, index_of_rest): (&str, usize) = {
        let first_space: usize = line
            .find(' ')
            .ok_or_else(|| Error::new("protocol error:  no space in response"))?;
        (&line[..first_space], first_space + 1)
    };
    match first_word {
        "+" => Ok(ReadResult::CommandContinuationRequest),
        "*" => read_untagged(&line[index_of_rest..]),
        _ => Ok(ReadResult::Response(Response::TaggedStatus(
            first_word.to_owned(),
            read_resp_cond_state(&line[index_of_rest..])?,
        ))),
    }
}

/// The result of any IMAP read operation, such as [read_response].
pub enum ReadResult {
    /// Server is awaiting client to send a continuation request.
    CommandContinuationRequest,
    /// Server has provided a response.
    Response(Response),
    // TODO Should Vec<Fetch> show up here?.  Better would be to stash it inside the LineReader?
    //  we're not returning anything out of that in this case right now anyway.
    /// Server has this many bytes for client to read.  Caller must read them and then read a line and pass to `LineReader`.
    FetchBytes(Vec<Fetch>, usize, LineReader),
    /// Server has sent a partial response and caller must read this many bytes and pass bo `ByteReader` in order to continue.
    NeedBytes(usize, ByteReader),
    /// Server has sent a partial response and caller must read one line and pass bo `LineReader` in order to continue.
    NeedLine(LineReader),
}

impl std::fmt::Debug for ReadResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadResult::CommandContinuationRequest => {
                f.debug_tuple("CommandContinuationRequest").finish()
            }
            ReadResult::Response(r) => f
                .debug_tuple("Response")
                .field(&format!("{:?}", r))
                .finish(),
            ReadResult::FetchBytes(_, n, reader) => f
                .debug_tuple("FetchBytes")
                .field(&"Vec<Fetch>")
                .field(n)
                .field(&format!("{:?}", reader))
                .finish(),
            ReadResult::NeedBytes(n, reader) => f
                .debug_tuple("NeedBytes")
                .field(n)
                .field(&format!("{:?}", reader))
                .finish(),
            ReadResult::NeedLine(reader) => f
                .debug_tuple("NeedLine")
                .field(&format!("{:?}", reader))
                .finish(),
        }
    }
}

pub struct ByteReader(Option<ByteReading>);

enum ByteReading {
    MailboxList(MailboxListReader),
}

impl ByteReader {
    fn new(reading: ByteReading) -> Self {
        Self(Some(reading))
    }

    pub fn read_bytes(mut self, bytes: &[u8]) -> Result<ReadResult> {
        match self.0.take().expect("ByteReader not reusable") {
            ByteReading::MailboxList(reader) => reader.read_bytes(bytes),
        }
    }

    // TODO implement this for use when caller decides to LOGOUT rather than continue
    // pub fn abort(mut self) {
    //     self.0 = None;
    // }
}

impl Drop for ByteReader {
    fn drop(&mut self) {
        assert!(self.0.is_none());
    }
}

impl std::fmt::Debug for ByteReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ByteReader").finish()
    }
}

pub struct LineReader(Option<LineReading>);

enum LineReading {
    Fetch(FetchReader),
    MailboxList(MailboxListReader),
}

impl LineReader {
    fn new(reading: LineReading) -> Self {
        Self(Some(reading))
    }

    pub fn read_line(mut self, line: &str) -> Result<ReadResult> {
        match self.0.take().expect("LineReader not reusable") {
            LineReading::Fetch(reader) => reader.read_line(line),
            LineReading::MailboxList(reader) => reader.read_line(line),
        }
    }

    // TODO implement this for use when caller decides to LOGOUT rather than continue
    // pub fn abort(mut self) {
    //     self.0 = None;
    // }
}

impl Drop for LineReader {
    fn drop(&mut self) {
        assert!(self.0.is_none());
    }
}

impl std::fmt::Debug for LineReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LineReader")
            .field(match &self.0 {
                None => &"None",
                Some(LineReading::Fetch(_)) => &"Fetch",
                Some(LineReading::MailboxList(_)) => &"MailboxList",
            })
            .finish()
    }
}

type Result<T> = std::result::Result<T, Error>;

// msg-att         = "(" (msg-att-dynamic / msg-att-static) *(SP (msg-att-dynamic / msg-att-static)) ")"
struct FetchReader {
    parens_open: u32,
}

impl FetchReader {
    fn start(line: &str) -> Result<ReadResult> {
        trace!("FetchReader::start({})", line);
        if !(line.starts_with('(') || line.starts_with(')')) {
            return Err(Error::new(format!(
                "protocol error:  msg-att doesn't start with '(' or ')':  {}",
                line
            )));
        }
        Self { parens_open: 0 }.read_line(line)
    }

    fn read_line(mut self, line: &str) -> Result<ReadResult> {
        let mut results: Vec<Fetch> = vec![];
        let mut start = 0;
        loop {
            trace!("FetchReader::read_line loop looking at");
            crate::logging::log_string_parts(log::Level::Trace, line, start, line.len());
            let msg_att = &line[start..];
            if msg_att.is_empty() {
                return Err(Error::new(
                    "protocol error:  FETCH response line ends without ')'",
                ));
            }
            match &msg_att[..1] {
                "(" => {
                    self.parens_open += 1;
                    start += 1;
                }
                ")" => {
                    trace!("FetchReader::read_line Done");
                    if self.parens_open > 1 {
                        return Err(Error::new(format!(
                            "protocol error:  {} more parentheses opened than closed",
                            self.parens_open
                        )));
                    }
                    return Ok(ReadResult::Response(Response::ServerData(
                        ServerData::Fetch(results),
                    )));
                }
                " " => {
                    start += 1;
                }
                unexpected => {
                    return Err(Error::new(format!(
                        "protocol error:  expected [ ()] not {}",
                        unexpected
                    )))
                }
            }
            crate::logging::log_string_parts(log::Level::Trace, line, start, line.len());
            // TODO why did i set this and then reset it
            let msg_att: &str = &line[start..];
            let mut iterator = msg_att.match_indices(&[' ', ')'][..]);
            let (end_of_word, matched_delimiter): (usize, &str) =
                iterator.next().ok_or_else(|| {
                    Error::new("protocol error:  missing next ' ' or ')' in FETCH response")
                })?;
            let word: &str = &msg_att[..end_of_word];
            trace!(
                "FetchReader::read_line end_of_word={} delimiter={}:  {}",
                end_of_word,
                matched_delimiter,
                word
            );
            match word {
                // TODO we get one of these two
                //  * 1 FETCH (FLAGS (\Seen \Deleted \Draft) UID 1)
                //  * 1 FETCH (UID 1 FLAGS (\Seen))
                //  * 1 FETCH (UID 1 BODY[] {181}
                // TODO in response to UID STORE we get the same data twice!
                //  => 1 UID STORE 1 -FLAGS (\Seen)
                //  <= * 1 FETCH (FLAGS () UID 1)
                //  <= * 1 FETCH (UID 1 FLAGS ())
                "UID" => {
                    if matched_delimiter == ")" {
                        return Err(Error::new("protocol error:  'UID' not followed by a uid"));
                    }
                    let (end_of_uid, _) = iterator
                        .next()
                        .ok_or_else(|| Error::new("protocol error:  missing next ' ' or ')'"))?;
                    start += end_of_uid;
                    let digits = &msg_att[end_of_word + 1..end_of_uid];
                    results.push(Fetch::Uid(Uid::from(read_nz_number(digits)?)));
                }
                "FLAGS" => {
                    if matched_delimiter == ")" {
                        return Err(Error::new("protocol error:  'FLAGS' not followed by flags"));
                    }
                    let flags_start = end_of_word + 1;
                    let flag_start = flags_start + 1;
                    if msg_att.len() < flag_start {
                        return Err(Error::new(format!(
                            "protocol error:  msg-att too short:  {}",
                            msg_att
                        )));
                    }
                    if &msg_att[flags_start..flag_start] != "(" {
                        return Err(Error::new("protocol error:  flags not start with '('"));
                    }
                    self.parens_open += 1;
                    let mut seen = false;
                    loop {
                        let (flag_end, matched_delimiter): (usize, &str) = iterator
                            .next()
                            .ok_or_else(|| Error::new("protocol error:  FLAGS end without ')'"))?;
                        trace!(
                            "FetchReader::read_line FLAGS loop matched_delim={} looking at",
                            matched_delimiter
                        );
                        crate::logging::log_string_parts(
                            log::Level::Trace,
                            msg_att,
                            flag_start,
                            msg_att.len(),
                        );
                        let flag: &str = &msg_att[flag_start..flag_end];
                        // TODO case
                        if flag == "\\Seen" {
                            seen = true;
                        }
                        if matched_delimiter == ")" {
                            self.parens_open -= 1;
                            start += flag_end + 1;
                            results.push(Fetch::Flags(seen));
                            break;
                        }
                    }
                }
                "BODY[]" => {
                    // RFC3501 doesn't seem to make any promise about ordering, so we might see the UID
                    // first and then have the bytes to save, or we might have to save the bytes first
                    // and then keep reading for the UID.
                    // That would be quite painful.
                    // All implementations I've encountered so far send UID before BODY.
                    // Let's see how far we can get without it?
                    let size_spec: &str = &msg_att[end_of_word + 1..];
                    let (size, one_past_end): (usize, usize) = read_literal_size(size_spec)?;
                    if one_past_end != size_spec.len() {
                        return Err(Error::new(format!(
                            "protocol error:  characters after size:  {}",
                            &size_spec[one_past_end..]
                        )));
                    }
                    if self.parens_open > 1 {
                        return Err(Error::new(format!(
                                    "protocol error:  {} parentheses opened when BODY[] received; should be 1",
                                    self.parens_open
                                )));
                    }
                    return Ok(ReadResult::FetchBytes(
                        results,
                        size,
                        LineReader::new(LineReading::Fetch(self)),
                    ));
                }
                "" => {
                    if matched_delimiter == ")" {
                        debug!("msg-att = ()?  okay...");
                    } else {
                        todo!("what is msg-att here: {}", msg_att);
                    }
                }
                r => todo!("what '{:?}'", r),
            }
        }
    }
}

// mailbox-list = "(" [mbx-list-flags] ")" SP (DQUOTE QUOTED-CHAR DQUOTE / nil) SP "INBOX" / astring
struct MailboxListReader {
    flags: String,
    // TODO bug-prone having mutually exclusive Options but it's so internal...
    name: Option<String>,
    reader: Option<AStringReader>,
}

impl MailboxListReader {
    fn start(line: &str) -> Result<ReadResult> {
        trace!("MailboxListReader::start({})", line);
        if !line.starts_with('(') {
            return Err(Error::new(
                "protocol error:  mailbox-list doesn't start with '('",
            ));
        }
        let mbx_list_flags_close: usize = line
            .find(')')
            .ok_or_else(|| Error::new("protocol error:  mailbox-list missing ')'"))?;
        // mbx_list_flags_close = 6 is minimum length:
        // 0123456
        // ) "/" f
        if line.len() < mbx_list_flags_close + 6 {
            return Err(Error::new("protocol error:  mailbox-list ends at ')'"));
        }
        // TODO handle separator.  Also it might be /nil/i
        let rest = if &line[mbx_list_flags_close + 2..mbx_list_flags_close + 3] == "\"" {
            let (separator, rest) = unquote(&line[mbx_list_flags_close + 2..])?;
            warn!("TODO handle mailbox separator {}", separator);
            warn!(
                "TODO after mailbox separator '{}'",
                &line[rest + mbx_list_flags_close + 2..]
            );
            rest + mbx_list_flags_close + 2
        } else {
            todo!("NIL separator not yet supported");
        };
        if line.len() - rest < 2 {
            return Err(Error::new(
                "protocol error:  mailbox-list missing mailbox name",
            ));
        }
        if &line[rest..rest + 1] != " " {
            return Err(Error::new(
                "protocol error:  mailbox-list missing space before mailbox name",
            ));
        }
        let flags = line[1..mbx_list_flags_close].to_lowercase();
        trace!("mbx-list-flags is '{}'", flags);
        Ok(match AStringReader::start(&line[rest + 1..])? {
            AStringReaderResult::NeedBytes(n, reader) => ReadResult::NeedBytes(
                n,
                ByteReader::new(ByteReading::MailboxList(Self {
                    flags,
                    name: None,
                    reader: Some(reader),
                })),
            ),
            AStringReaderResult::Done(value, _) => {
                trace!("mailbox is '{}'", value);
                ReadResult::Response(Response::ServerData(ServerData::List(value, flags)))
            }
        })
    }

    // TODO bug-prone having both but it's so internal...
    fn read_bytes(self, bytes: &[u8]) -> Result<ReadResult> {
        Ok(ReadResult::NeedLine(LineReader::new(
            LineReading::MailboxList(Self {
                flags: self.flags,
                name: Some(self.reader.expect("AStringReader to be here").read(bytes)?),
                reader: None,
            }),
        )))
    }
    fn read_line(self, line: &str) -> Result<ReadResult> {
        if !line.is_empty() {
            return Err(Error::new(format!(
                "protocol error:  extraneous bytes after mailbox-list:  {}",
                line
            )));
        }
        Ok(ReadResult::Response(Response::ServerData(
            ServerData::List(self.name.expect("mailbox name to be here"), self.flags),
        )))
    }
}

fn read_untagged(line: &str) -> Result<ReadResult> {
    trace!("read_untagged({})", line);
    if line.is_empty() {
        return Err(Error::new("protocol error:  empty untagged response"));
    }
    let (word, rest) = match line.find(' ') {
        Some(index) => (line[..index].to_ascii_uppercase(), Some(index + 1)),
        None => (line.to_ascii_uppercase(), None),
    };
    match word.as_str() {
        "OK" => {
            // TODO NO and BAD may appear here too!
            let index_of_resp_text = rest.ok_or_else(|| {
                Error::new("protocol error:  resp-text missing from resp-cond-state")
            })?;
            let (code, _) = read_resp_text(&line[index_of_resp_text..])?;
            Ok(ReadResult::Response(Response::UntaggedStatus(Status::Ok(
                code,
            ))))
        }
        // "LIST" SP mailbox-list
        "LIST" => rest
            .map(|index| MailboxListReader::start(&line[index..]))
            .ok_or_else(|| Error::new("protocol error:  LIST response missing mailbox-list"))?,
        "ESEARCH" => {
            let messages = match rest {
                None => &line[..0],
                Some(rest) => &line[rest..],
            };
            trace!("captured messages from search: '{}'", messages);
            Ok(ReadResult::Response(Response::ServerData(
                ServerData::ESearch(read_esearch_response(messages)?),
            )))
        }
        "SEARCH" => {
            let messages = match rest {
                None => &line[..0],
                Some(rest) => &line[rest..],
            };
            trace!("captured messages from search: '{}'", messages);
            Ok(ReadResult::Response(Response::ServerData(
                ServerData::Search(read_search_response(messages)?),
            )))
        }
        "CAPABILITY" => {
            let capabilities = match rest {
                None => &line[..0],
                Some(rest) => &line[rest..],
            };
            Ok(ReadResult::Response(Response::ServerData(
                ServerData::Capability(read_capability_data(capabilities)),
            )))
        }
        "BYE" => todo!("handle BYE: {}", line),
        _ => {
            match rest {
                None => {
                    trace!("ignoring {}", word);
                    Ok(ReadResult::Response(Response::ServerData(
                        ServerData::Unknown,
                    )))
                }
                Some(rest_index) => {
                    // We have some cases where `word` is a number and there's a second word (`word2`) we need to look at.
                    let (word2, word2_rest) = match line[rest_index..].find(' ') {
                        None => (line[rest_index..].to_ascii_uppercase(), None),
                        Some(index) => (
                            line[rest_index..rest_index + index].to_ascii_uppercase(),
                            Some(rest_index + index + 1),
                        ),
                    };
                    match word2.as_str() {
                        "EXISTS" => match word.parse::<u32>() {
                            Ok(exists) => Ok(ReadResult::Response(Response::ServerData(
                                ServerData::Exists(exists),
                            ))),
                            _ => Ok(ReadResult::Response(Response::ServerData(
                                ServerData::Unknown,
                            ))),
                        },
                        // nz-number SP "FETCH" SP msg-att
                        // nz-number is the message sequence number:  we don't care.
                        "FETCH" => word2_rest
                            .map(|rest_index| FetchReader::start(&line[rest_index..]))
                            .ok_or_else(|| {
                                Error::new("protocol error:  FETCH response missing msg-att")
                            })?,
                        _ => {
                            trace!("ignoring {} and {}", word, word2);
                            Ok(ReadResult::Response(Response::ServerData(
                                ServerData::Unknown,
                            )))
                        }
                    }
                }
            }
        }
    }
}

fn unquote(quoted: &str) -> Result<(String, usize)> {
    let mut result = String::new();
    let mut escaped = false;
    // Assume first byte is " and skip that.
    for (i, c) in quoted[1..].char_indices() {
        if escaped {
            escaped = false;
            result.push(c);
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            return Ok((result, i + 2));
        } else {
            result.push(c);
        }
    }
    Err(Error::new("protocol error:  str missing close quote"))
}

// resp-text       = ["[" resp-text-code "]" SP] text
fn read_resp_text(resp_text: &str) -> Result<(ResponseCode, &str)> {
    if resp_text.is_empty() {
        return Err(Error::new("protocol error: resp-text is empty"));
    }
    if &resp_text[0..1] != "[" {
        return Ok((ResponseCode::Unknown, resp_text));
    }
    let close_bracket: usize = resp_text
        .find(']')
        .ok_or_else(|| Error::new("protocol error:  no close bracket in resp-text"))?;
    let text = if close_bracket + 1 == resp_text.len() {
        debug!("GMAIL QUIRK resp-text:  {}", resp_text);
        // GMail responds with
        //    * OK [HIGHESTMODSEQ 8869]
        // RFC 3501 defines it as
        //    resp-text       = ["[" resp-text-code "]" SP] text
        //    text            = 1*TEXT-CHAR
        // The text is not optional, and if the optional bracketed text MUST be followed by a space.
        &resp_text[..0]
    } else {
        if resp_text.len() < close_bracket + 2 {
            return Err(Error::new(format!(
                "protocol error:  resp-text too short:  {}",
                resp_text
            )));
        }
        if &resp_text[close_bracket + 1..close_bracket + 2] != " " {
            return Err(Error::new(
                "protocol error:  after resp-text-code is something not a space",
            ));
        }
        &resp_text[close_bracket + 2..]
    };
    let (status, resp_text_code) = match resp_text[1..close_bracket].find(' ') {
        Some(index) => {
            if index + 2 >= close_bracket {
                return Err(Error::new(format!(
                    "protocol error:  resp-text too short:  {}",
                    resp_text
                )));
            }
            (
                resp_text[1..index + 1].to_ascii_uppercase(),
                &resp_text[index + 2..close_bracket],
            )
        }
        None => (
            resp_text[1..close_bracket].to_ascii_uppercase(),
            &resp_text[..1],
        ),
    };
    Ok(match status.as_str() {
        //   resp-code-apnd  = "APPENDUID" SP nz-number SP append-uid
        "APPENDUID" => (read_appenduid(resp_text_code)?, text),
        "CAPABILITY" => (
            ResponseCode::Capability(read_capability_data(resp_text_code)),
            text,
        ),
        //   resp-code-copy  = "COPYUID" SP nz-number SP uid-set SP uid-set
        "COPYUID" => (read_copyuid(resp_text_code)?, text),
        // "UIDNEXT" SP nz-number
        "UIDNEXT" => {
            let result = (
                ResponseCode::UidNext(Uid::from(read_nz_number(resp_text_code)?)),
                text,
            );
            trace!("{:?}", result);
            result
        }
        "UIDVALIDITY" => (
            ResponseCode::UidValidity(UidValidity::from(read_nz_number(resp_text_code)?)),
            text,
        ),
        _ => {
            debug!("Unknown response code {} {}", status, text);
            (ResponseCode::Unknown, text)
        }
    })
}

fn read_resp_cond_state(resp_cond_state: &str) -> Result<Status> {
    let index: usize = resp_cond_state.find(' ').ok_or_else(|| {
        Error::new(format!(
            "protocol error:  can't find ' ' in resp-cond-state:  {}",
            resp_cond_state
        ))
    })?;
    if index + 1 >= resp_cond_state.len() {
        return Err(Error::new(format!(
            "protocol error:  resp-cond-state too short:  {}",
            resp_cond_state
        )));
    }
    match &resp_cond_state[..index] {
        "OK" => {
            let (code, _) = read_resp_text(&resp_cond_state[index + 1..])?;
            Ok(Status::Ok(code))
        }
        "NO" => {
            let (code, text) = read_resp_text(&resp_cond_state[index + 1..])?;
            Ok(Status::No(code, text.to_owned()))
        }
        "BAD" => {
            let (code, text) = read_resp_text(&resp_cond_state[index + 1..])?;
            Ok(Status::Bad(code, text.to_owned()))
        }
        trash => Err(Error::new(format!(
            "protocol error:  resp-cond-state must start with (OK | NO | BAD) not {}",
            trash
        ))),
    }
}

// atom-specials   = "(" / ")" / "{" / SP / CTL / list-wildcards /
//                   quoted-specials / resp-specials
// list-wildcards  = "%" / "*"
// quoted-specials = DQUOTE / "\"
// resp-specials   = "]"
const ATOM_SPECIALS: &[char] = &['(', ')', '{', ' ', '%', '*', '"', '\\', ']'];

// Read one 'astring', reading additional bytes from the server if it's a 'literal'.
// Returns (slice of the fully-read astring, slice of the astring parameter not processed herein).
// The full specification of 'astring' follows, but all we need care about it:
// - non-double-quoted-and-no-whitespace-word
// - "double-quoted text with backslash-escaping"
// - {N}\r\n where N is non-zero unsigned 32-bit number of bytes to read
// astring              = 1*ASTRING-CHAR / string
// ASTRING-CHAR         = ATOM-CHAR / resp-specials
// ATOM-CHAR            = <any CHAR except atom-specials>
// atom-specials        = "(" / ")" / "{" / SP / CTL / list-wildcards / quoted-specials / resp-specials
// list-wildcards       = "%" / "*"
// literal              = "{" number "}" CRLF *CHAR8
//                        ; Number represents the number of CHAR8s
// number               = 1*DIGIT
//                        ; Unsigned 32-bit integer
// quoted               = DQUOTE *QUOTED-CHAR DQUOTE
// QUOTED-CHAR          = <any TEXT-CHAR except quoted-specials> / "\" quoted-specials
// quoted-specials      = DQUOTE / "\"
// resp-specials        = "]"
// string               = quoted / literal
enum AStringReaderResult {
    NeedBytes(usize, AStringReader),
    Done(String, usize),
}
struct AStringReader(usize);

impl AStringReader {
    pub fn start(line: &str) -> Result<AStringReaderResult> {
        if line.is_empty() {
            return Err(Error::new("protocol error:  empty astring"));
        }
        Ok(match &line[..1] {
            "{" => {
                let (n, one_past_end) = read_literal_size(line)?;
                if one_past_end != line.len() {
                    return Err(Error::new(format!(
                        "protocol error: extraneous bytes after {{N}}:  {}",
                        &line[one_past_end..]
                    )));
                }
                AStringReaderResult::NeedBytes(n, Self(n))
            }
            "\"" => {
                let (value, rest_index) = unquote(line)?;
                AStringReaderResult::Done(value, rest_index)
            }
            _ => {
                let end_of_atom = line.find(ATOM_SPECIALS).unwrap_or(line.len());
                // TODO end_of_atom not tested!  Only use of AStringReader is MailboxListReader,
                //  whose astring comes at the end of the line so it doesn't care.
                AStringReaderResult::Done(line[..end_of_atom].to_string(), end_of_atom)
            }
        })
    }

    pub fn read(self, bytes: &[u8]) -> Result<String> {
        if bytes.len() != self.0 {
            Err(Error::new(format!(
                "INTERNAL ERROR:  AStringReader expected {} bytes, got {}",
                self.0,
                bytes.len()
            )))
        } else {
            Ok(std::str::from_utf8(bytes)
                .map_err(|e| {
                    Error::describe(
                        e,
                        format_args!("protocol error:  AStringReader requires UTF-8"),
                    )
                })?
                .to_owned())
        }
    }
}

/// Returns (the literal size, one past the close brace).
fn read_literal_size(literal: &str) -> Result<(usize, usize)> {
    let end: usize = literal.find('}').ok_or_else(|| {
        Error::new(format!(
            "protocol error:  close brace not found in literal {}",
            literal
        ))
    })?;
    let size_str = &literal[1..end];
    trace!("read_literal_size({}[1..{}]) -> {}", literal, end, size_str);
    Ok((
        size_str.parse().map_err(|e| {
            Error::describe(
                e,
                format_args!("protocol error decoding literal size {}", size_str),
            )
        })?,
        end + 1,
    ))
}

// nz-number SP append-uid
fn read_appenduid(appenduid: &str) -> Result<ResponseCode> {
    match appenduid.split(' ').collect::<Vec<_>>().as_slice() {
        [uidvalidity, uid] => Ok(ResponseCode::AppendUid(
            UidValidity::from(read_nz_number(uidvalidity)?),
            Uid::from(read_nz_number(uid)?),
        )),
        _ => Err(Error::new(format!(
            "protocol error:  APPENDUID response too small:  {}",
            appenduid
        ))),
    }
}

// nz-number SP uid-set SP uid-set
fn read_copyuid(copyuid: &str) -> Result<ResponseCode> {
    match copyuid.split(' ').collect::<Vec<_>>().as_slice() {
        [uid_validity, _, uid] => Ok(ResponseCode::CopyUid(
            UidValidity::from(read_nz_number(uid_validity)?),
            Uid::from(read_nz_number(uid)?),
        )),
        _ => Err(Error::new(format!(
            "protocol error:  COPYUID response too small:  {}",
            copyuid
        ))),
    }
}

// nz-number       = digit-nz *DIGIT
//                     ; Non-zero unsigned 32-bit integer
//                     ; (0 < n < 4,294,967,296)
fn read_nz_number(s: &str) -> Result<std::num::NonZeroU32> {
    s.parse()
        .map_err(|e| Error::describe(e, format_args!("protocol error:  nz-number")))
}

fn read_capability_data(s: &str) -> Capabilities {
    let result = Capabilities::from(
        nmh::hacks::split(s)
            .map(read_capability)
            .collect::<std::collections::BTreeSet<_>>(),
    );
    debug!("read {:?} from {}", result, s);
    result
}

fn read_capability(s: &str) -> Capability {
    let upper: String = s.to_ascii_uppercase();
    match upper.split('=').collect::<Vec<_>>().as_slice() {
        ["AUTH", "PLAIN"] => return Capability::Auth(nmh::netsec::sasl::Mechanism::Plain),
        ["AUTH", "XOAUTH2"] => return Capability::Auth(nmh::netsec::sasl::Mechanism::XOAuth2),
        _ => {}
    }
    match upper.as_str() {
        "ESEARCH" => Capability::ESearch,
        "IMAP4REV1" => Capability::IMAP4Rev1,
        "MOVE" => Capability::Move,
        "SASL-IR" => Capability::SASLIR,
        "STARTTLS" => Capability::StartTLS,
        "UIDPLUS" => Capability::UIDPlus,
        _ => Capability::Unknown(upper),
    }
}

// mailbox-data    =  "SEARCH" *(SP nz-number)
// <= * SEARCH 2 3 4 5 7 8 9 10 11
fn read_search_response(s: &str) -> Result<uid::Set> {
    let mut uids = uid::Set::new();
    for uid_result in nmh::hacks::split(s).map(read_nz_number) {
        uids.insert(uid_result?.into());
    }
    Ok(uids)
}

// esearch-response   = "ESEARCH" [search-correlator] [SP "UID"] *(SP search-return-data)
// <= * ESEARCH (TAG "A283") UID ALL 2,10:11
fn read_esearch_response(s: &str) -> Result<uid::Set> {
    let uid_indicator = discard_search_correlator(s)?;
    let return_data = discard_search_uid(uid_indicator)?;
    if return_data.is_empty() {
        // When no messages are returned, Dovecot legally omits search-return-data; Panda does not.
        Ok(uid::Set::new())
    } else {
        let sequence_set = discard_search_all(return_data)?;
        read_sequence_set(sequence_set)
    }
}

// TODO multi-line literals are allowed or tag-string.  We don't use tags that
//  would REQUIRE multi-line literals, but nevertheless it is perfectly legal
//  for a server to return them to us that way.
// search-correlator  = SP "(" "TAG" SP tag-string ")"
// tag-string         = string
fn discard_search_correlator(s: &str) -> Result<&str> {
    // TODO this was supposed to start with a space.
    match s.find('(') {
        None => Ok(s),
        Some(open) => match s.find(')') {
            None => todo!(
                "protocol error:  search-correlator open paren without close paren: {}",
                s
            ),
            Some(close) => Ok(&s[open + close + 1..]),
        },
    }
}

fn discard_search_uid(s: &str) -> Result<&str> {
    // RFC 4731 3.1.  New SEARCH/UID SEARCH Result Options says this is required since we UID ESEARCH:
    //  "An extended UID SEARCH command MUST cause an ESEARCH response with the UID indicator present."
    if !s.starts_with(" UID") {
        todo!("protocol error:  search-response missing UID indicator")
    }
    Ok(&s[4..])
}

// search-return-data = search-modifier-name SP search-return-value
// search-return-data = "ALL" SP sequence-set
fn discard_search_all(s: &str) -> Result<&str> {
    if !s.starts_with(" ALL ") {
        todo!("protocol error:  search-modifier-name ALL required")
    }
    Ok(&s[5..])
}

// sequence-set    = (seq-number / seq-range) *("," sequence-set)
fn read_sequence_set(s: &str) -> Result<uid::Set> {
    let mut uids = uid::Set::new();
    for seq_set in s.split(',') {
        match seq_set.split(':').collect::<Vec<_>>().as_slice() {
            [uid] => {
                uids.insert(read_nz_number(uid)?.into());
            }
            [beg, end] => {
                let beg_u32: u32 = read_nz_number(beg)?.into();
                let end_u32: u32 = read_nz_number(end)?.into();
                for uid in beg_u32..end_u32 + 1 {
                    uids.insert(uid);
                }
            }
            _ => todo!("protocol error:  > 2 colons in {}", seq_set),
        }
    }
    Ok(uids)
}

#[cfg(test)]
mod tests;
