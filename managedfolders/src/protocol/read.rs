//! folder manager protocol [Message] reading
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use crate::{parse_components, Error, Message, Result};

pub fn read_message<'a, T: std::io::Read>(
    message_buffer: &'a mut [u8],
    stream: &mut T,
) -> Result<Message<'a>> {
    let (end_of_len, mut bytes_read) = read_line(message_buffer, stream)?;
    let read_str = std::str::from_utf8(&message_buffer[..bytes_read])?;
    if bytes_read < 6 {
        return Err(Error::new(format!(
            "protocol error:  shortest possible message is 6 bytes not {}:  {}",
            bytes_read, read_str
        )));
    }
    if !read_str.starts_with("len:") {
        return Err(Error::new(format!(
            "protocol error:  must start with len not {}",
            read_str
        )));
    }
    let len: usize = read_str[4..end_of_len].parse().map_err(|e| {
        Error::describe(
            e,
            format_args!(
                "protocol error:  parse len component of message:  {}",
                read_str
            ),
        )
    })?;
    while bytes_read < len {
        bytes_read += read(&mut message_buffer[bytes_read..len], stream)?;
    }
    Ok(Message::from(parse_components(std::str::from_utf8(
        &message_buffer[end_of_len + 1..len],
    )?)?))
}

// return (end_of_line, bytes_read)
fn read_line<T: std::io::Read>(buf: &mut [u8], stream: &mut T) -> Result<(usize, usize)> {
    let max = std::cmp::min(15, buf.len());
    let mut bytes_read = 0;
    // TODO timeout
    loop {
        let this_read = read(&mut buf[bytes_read..max], stream)?;
        if this_read == 0 {
            return Err(Error::new("protocol error:  zero bytes read"));
        }
        let previous_read = bytes_read;
        bytes_read += this_read;
        for (i, byte) in buf.iter().enumerate().take(bytes_read).skip(previous_read) {
            if *byte == 10 {
                return Ok((i, bytes_read));
            }
        }
        if bytes_read == max {
            return Err(Error::new(format!(
                "protocol error:  can't find newline within {} bytes",
                max
            )));
        }
    }
}

fn read<T: std::io::Read>(buf: &mut [u8], stream: &mut T) -> Result<usize> {
    stream
        .read(buf)
        .map_err(|e| Error::describe(e, format_args!("read")))
}

#[cfg(test)]
mod tests;
