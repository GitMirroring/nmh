//! rules for including or excluding mailboxes
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.

use crate::regex::Regex;

#[derive(Debug)]
pub struct MailboxRules(Vec<Rule>);

/// These rules determine whether to include or exclude mailboxes from `inc(1)`.
impl MailboxRules {
    pub fn new() -> Self {
        Self(vec![])
    }

    /// Mark mailboxes whose names match `pattern` for inclusion.
    pub fn include(&mut self, pattern: Regex) {
        self.0.push(Rule {
            pattern,
            include: true,
        })
    }

    /// Mark mailboxes whose names match `pattern` for exclusion.
    pub fn exclude(&mut self, pattern: Regex) {
        self.0.push(Rule {
            pattern,
            include: false,
        })
    }

    /// Return whether the mailbox named `mailbox` should be be included.
    pub fn included(&self, mailbox: &str) -> bool {
        let mut include = true;
        for rule in &self.0 {
            if rule.pattern.matches(mailbox) {
                include = rule.include;
            }
        }
        include
    }
}

#[derive(Debug)]
struct Rule {
    pattern: Regex,
    include: bool,
}
