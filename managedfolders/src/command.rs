//! folder manager command types
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use nmh::{folder, message};

use crate::{Error, Message};

#[derive(Debug)]
pub struct UpdateDraft {
    pub folder: folder::Name,
    pub msgnum: message::Number,
}

impl UpdateDraft {
    pub fn new(message: &Message) -> Result<Self, Error> {
        Ok(Self {
            folder: get_as_folder_name(message, "folder")?,
            msgnum: message
                .get("msg")
                .ok_or_else(|| Error::new("msg component missing from request"))?
                .parse()?,
        })
    }
}

#[derive(Debug)]
pub struct Folder {
    pub folder: folder::Name,
}

impl Folder {
    pub fn new(message: &Message) -> Result<Self, Error> {
        Ok(Self {
            folder: get_as_folder_name(message, "folder")?,
        })
    }
}

#[derive(Debug)]
pub struct Pick<'a> {
    pub folder: folder::Name,
    pub msgs: Vec<&'a str>,
    pub need_unseen: bool,
}

impl<'a> Pick<'a> {
    pub fn new(message: &'a Message<'a>) -> Result<Self, Error> {
        Ok(Self {
            folder: get_as_folder_name(message, "folder")?,
            msgs: match message.get("msgs") {
                None => todo!("no msgs component"),
                Some(value) => non_empty_str_vec(value.trim()),
            },
            need_unseen: match message.get("needunseen") {
                None => todo!("no needunseen component"),
                Some(value) => match value {
                    "0" => false,
                    "1" => true,
                    _ => todo!("needunseen must be 0 or 1"),
                },
            },
        })
    }
}

#[derive(Debug)]
pub struct RefileFile {
    pub file_path: std::path::PathBuf,
    pub dst_folder: folder::Name,
}

impl RefileFile {
    pub fn new(message: &Message) -> Result<Self, Error> {
        Ok(Self {
            file_path: match message.get("file") {
                None => todo!("no file component"),
                Some(value) => std::path::Path::new(value).to_path_buf(),
            },
            dst_folder: get_as_folder_name(message, "dest")?,
        })
    }
}

#[derive(Debug)]
pub struct Mark<'a> {
    pub folder: folder::Name,
    pub msgs: Vec<&'a str>,
    pub sequences: Vec<&'a str>,
}

impl<'a> Mark<'a> {
    pub fn new(message: &'a Message<'a>) -> Result<Self, Error> {
        Ok(Self {
            folder: get_as_folder_name(message, "folder")?,
            msgs: match message.get("msgs") {
                None => todo!("no msgs component"),
                Some(value) => non_empty_str_vec(value.trim()),
            },
            sequences: match message.get("seqs") {
                None => todo!("no seqs component"),
                Some(value) => non_empty_str_vec(value.trim()),
            },
        })
    }
}

#[derive(Debug)]
pub struct RefileMove<'a> {
    pub src_folder: folder::Name,
    pub msgs: Vec<&'a str>,
    pub dst_folder: folder::Name,
}

impl<'a> RefileMove<'a> {
    pub fn new(message: &'a Message<'a>) -> Result<Self, Error> {
        Ok(Self {
            src_folder: get_as_folder_name(message, "folder")?,
            msgs: match message.get("msgs") {
                None => todo!("no msgs component"),
                Some(value) => non_empty_str_vec(value.trim()),
            },
            dst_folder: get_as_folder_name(message, "dest")?,
        })
    }
}

#[derive(Debug)]
pub struct Rmm<'a> {
    pub folder: folder::Name,
    pub msgs: Vec<&'a str>,
}

impl<'a> Rmm<'a> {
    pub fn new(message: &'a Message<'a>) -> Result<Self, Error> {
        Ok(Self {
            folder: get_as_folder_name(message, "folder")?,
            msgs: match message.get("msgs") {
                None => todo!("no msgs component"),
                Some(value) => non_empty_str_vec(value.trim()),
            },
        })
    }
}

fn get_as_folder_name(message: &Message, name: &str) -> Result<folder::Name, Error> {
    folder::Name::from_utf8(
        std::path::Path::new(
            message
                .get(name)
                .ok_or_else(|| Error::new(format!("{} component missing from request", name)))?,
        )
        .to_path_buf(),
    )
}

fn non_empty_str_vec(s: &str) -> Vec<&str> {
    let result: Vec<&str> = nmh::hacks::split(s).collect();
    if result.is_empty() {
        todo!("missing required strs")
    }
    result
}
