//! poor man's component parser
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

// TODO this poor man's component parser is used two ways:
//  1. managed_folders::protocol::read::read_message
//      instead use mh_folder_manager_protocol_read_message
//  2. imap-folder-manager reading .mh_sequences
//      instead use seq_read (but need to stop it from readdir(3) first)
//  Or just use m_getfld2 directly.
#[derive(Debug, PartialEq, Eq)]
pub struct Components<'a> {
    // TODO this is super lazy because i currently have single-value fields and all multiple-value
    //  fields are ORDERED but this is currently bug-prone.
    //  We don't want BTreeMap; want to preserve insertion order.
    map: std::collections::HashMap<&'a str, &'a str>,
    vec: Vec<(&'a str, &'a str)>,
}

impl<'a> Components<'a> {
    pub fn new() -> Self {
        Self {
            map: std::collections::HashMap::new(),
            vec: Vec::new(),
        }
    }

    pub fn push(&mut self, component: (&'a str, &'a str)) {
        self.map.insert(component.0, component.1);
        self.vec.push(component)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.map.get(name).copied()
    }

    pub fn iter(&self) -> std::slice::Iter<(&str, &str)> {
        self.vec.iter()
    }
}
