//! simple LMDB wrapper, just enough for nmh
//
// This code is Copyright (c) 2022, by the authors of nmh.  See the
// COPYRIGHT file in the root directory of the nmh distribution for
// complete copyright information.
//!
//! [Env] controls an LMDB environment, which contains one or more databases
//! named by [str] (LMDB appears to support arbitrary bytes as database names
//! but we have no need to stray beyond UTF-8).  It's unclear whether having
//! more than one `MDB_env` open in a single thread is meant to be allowed,
//! but light testing shows that it works.
//!
//! [Dbi] handles are unique to the parent [Env].  Attempts to use a `Dbi`
//! opened with one `Env` with will not cause memory corruption, but they will
//! result in either a run-time error (if the index is out of range) or a read
//! or write from the wrong database.
//!
//! A [Txn] is required to read from or write to a database.  Only one `Txn`
//! is allowed per environment per thread, and since we only use one thread,
//! we enforce this by having `Txn` take possession of the parent [Env].
//! [Txn] may be opened for reading or for reading and writing; we expect
//! higher level abstractions to make any desired separation between these
//! kinds of transactions.
//!
//! [Cursor] builds upon [Txn] to offer iteration over keys and values.
//! A `Cursor` holds onto a reference to its parent `Txn` to ensure the latter
//! outlives the former.

use std::os::raw::{c_char, c_int, c_uint, c_void};

use nmh::Error;

use super::Result;

mod c;
use c::*;

// TODO
// https://www.openldap.org/lists/openldap-technical/201409/msg00075.html
// Before starting any other threads:
//   1. Create the environment.
//   2. Open a transaction.
//   3. Open all DBI handles the app will need.
//   4. Commit the transaction.
// After that use the DBI handles freely among any transactions/threads.
pub struct Env {
    env: *mut MDB_env,
    dbi: Vec<MDB_dbi>,
}

impl Env {
    /// Open an LMDB environment.  LMDB does not seem to offer a way to require
    /// the environment exist or not.
    /// `path` must be an existing directory in any case.
    pub fn open(path: &std::path::Path) -> Result<Self> {
        use std::os::unix::ffi::OsStrExt as _;
        let path: &[u8] = path.as_os_str().as_bytes();
        // Makes a copy of the byte array.  Wasteful, and we do this fairly often, but gut says not
        // a problem.  Don't avoid the copy without profiling.
        let path = std::ffi::CString::new(path).expect("Path not to contain null byte");

        let mut env: *mut MDB_env = std::ptr::null_mut();
        unsafe { result(mdb_env_create(&mut env)) }?;
        let env = Self::new(env);
        // TODO Put the MDB_env into a builder whose build returns mdb_env_open().
        unsafe {
            result(mdb_env_set_maxdbs(env.env, 2))?;
            result(mdb_env_set_mapsize(env.env, 1073741824))?;
            result(mdb_env_open(env.env, path.as_ptr(), 0, 0o600))?;
        }
        Ok(env)
    }

    fn new(env: *mut MDB_env) -> Self {
        Self { env, dbi: vec![] }
    }

    /// Returns index of `dbi`.
    fn add_dbi(&mut self, dbi: MDB_dbi) -> usize {
        let i = self.dbi.len();
        self.dbi.push(dbi);
        i
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        unsafe { mdb_env_close(self.env) }
    }
}

/// A [MDB_dbi] is only valid for the [MDB_env] it was opened with.
/// We enforce this by making [Dbi] an index into a list of [MDB_dbi] in [Env].
#[derive(Clone, Copy)]
pub struct Dbi(usize);

impl Dbi {
    /// Create a database.  Returns [Err] if it already exists.
    pub fn create(env: &mut Env, name: &str) -> Result<Self> {
        // SAFETY: only passing valid flags
        unsafe { Self::new(env, name, MDB_INTEGERKEY | MDB_CREATE) }
    }

    /// Open a database.  Returns [Err] if it does not exist.
    pub fn open(env: &mut Env, name: &str) -> Result<Self> {
        // SAFETY: only passing valid flags
        unsafe { Self::new(env, name, MDB_INTEGERKEY) }
    }

    /// SAFETY: It's unclear how [mdb_dbi_open] reacts to invalid flags.
    unsafe fn new(env: &mut Env, name: &str, flags: c_uint) -> Result<Self> {
        let txn = txn::begin(env.env, 0)?;
        // Makes a copy of the byte array.  Wasteful, and we do this fairly often, but gut says not
        // a problem.  Don't avoid the copy without profiling.
        let name = std::ffi::CString::new(name).expect("db name not to contain null byte");
        let name_char: *const c_char = name.as_ptr();
        let mut dbi: MDB_dbi = 0;
        match result(mdb_dbi_open(txn, name_char, flags, &mut dbi)) {
            Err(e) => {
                mdb_txn_abort(txn);
                return Err(e);
            }
            Ok(()) => result(mdb_txn_commit(txn))?,
        }
        Ok(Dbi(env.add_dbi(dbi)))
    }
}

/// A [Drop] impl aborts the transaction unless [Txn::abort] or [Txn::commit] is called.
pub struct Txn {
    txn: *mut MDB_txn,
    env: Env,
}

impl Txn {
    pub fn begin_read_only(env: Env) -> Result<Self> {
        // SAFETY: only passing valid flags
        let txn = unsafe { txn::begin(env.env, MDB_RDONLY) }?;
        Ok(Self { txn, env })
    }

    pub fn begin_read_write(env: Env) -> Result<Self> {
        // SAFETY: only passing valid flags
        let txn = unsafe { txn::begin(env.env, 0) }?;
        Ok(Self { txn, env })
    }

    /// Insert a new key/value pair.  Errors if key is already present.
    pub fn insert(&mut self, dbi: Dbi, key: &mut [u8], value: &mut [u8]) -> Result<()> {
        unsafe {
            result(mdb_put(
                self.txn,
                self.env.dbi[dbi.0],
                &mut MDB_val::from(key),
                &mut MDB_val::from(value),
                MDB_NOOVERWRITE,
            ))
        }
    }

    pub fn get<T, F>(&self, dbi: Dbi, key: &mut [u8], reader: F) -> Result<Option<T>>
    where
        F: Fn(&[u8]) -> T,
    {
        // SAFETY: immediately copy the data pointed to by the [mdb_get] return value
        match unsafe { self.get_unsafe(dbi, key) } {
            Ok(Some(value)) => Ok(Some(reader(value))),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn del(&mut self, dbi: Dbi, key: &mut [u8]) -> Result<()> {
        let mut key = MDB_val::from(key);
        let val = std::ptr::null_mut();
        unsafe { result(mdb_del(self.txn, self.env.dbi[dbi.0], &mut key, val)) }
    }

    pub fn abort(mut self) -> Env {
        let env = std::mem::replace(&mut self.env, Env::new(std::ptr::null_mut()));
        let txn = self.txn;
        std::mem::forget(self);
        unsafe { mdb_txn_abort(txn) }
        env
    }

    pub fn commit(mut self) -> Result<Env> {
        let env = std::mem::replace(&mut self.env, Env::new(std::ptr::null_mut()));
        let txn = self.txn;
        std::mem::forget(self);
        unsafe { result(mdb_txn_commit(txn)) }?;
        Ok(env)
    }

    /// SAFETY:
    /// [mdb_get] documentation says:
    ///   - Values returned from the database are valid only until a
    ///   subsequent update operation, or the end of the transaction.
    /// We enforce the latter constraint with explicit lifetime, but not the
    /// former.  [get] makes this safe by only returning deserialized copies.
    pub unsafe fn get_unsafe<'a>(&'a self, dbi: Dbi, key: &mut [u8]) -> Result<Option<&'a [u8]>> {
        let mut key = MDB_val::from(key);
        let mut val = MDB_val::null();
        match mdb_get(self.txn, self.env.dbi[dbi.0], &mut key, &mut val) {
            MDB_SUCCESS => Ok(Some(val.as_slice(&self))),
            MDB_NOTFOUND => Ok(None),
            err_code => Err(error(err_code)),
        }
    }
}

impl Drop for Txn {
    fn drop(&mut self) {
        if !self.txn.is_null() {
            unsafe { mdb_txn_abort(self.txn) }
        }
    }
}

pub struct Cursor<'a> {
    cursor: *mut MDB_cursor,
    txn: &'a Txn,
}

impl<'a> Cursor<'a> {
    pub fn open(txn: &'a Txn, dbi: Dbi) -> Result<Self> {
        let mut cursor: *mut MDB_cursor = std::ptr::null_mut();
        unsafe {
            result(mdb_cursor_open(txn.txn, txn.env.dbi[dbi.0], &mut cursor))?;
        }
        Ok(Self { cursor, txn })
    }

    /// Return key and value for first key greater than or equal to requested key.
    pub fn first_ge<K, V, KF, VF>(
        &mut self,
        key: &mut [u8],
        key_reader: KF,
        val_reader: VF,
    ) -> Result<Option<(K, V)>>
    where
        KF: Fn(&[u8]) -> K,
        VF: Fn(&[u8]) -> V,
    {
        let key = MDB_val::from(key);
        let val = MDB_val::null();
        // SAFETY: only passing valid op
        unsafe { self.read(key, val, MDB_SET_RANGE, key_reader, val_reader) }
    }

    pub fn last<K, V, KF, VF>(&mut self, key_reader: KF, val_reader: VF) -> Result<Option<(K, V)>>
    where
        KF: Fn(&[u8]) -> K,
        VF: Fn(&[u8]) -> V,
    {
        let key = MDB_val::null();
        let val = MDB_val::null();
        // SAFETY: only passing valid op
        unsafe { self.read(key, val, MDB_LAST, key_reader, val_reader) }
    }

    pub fn next<K, V, KF, VF>(&mut self, key_reader: KF, val_reader: VF) -> Result<Option<(K, V)>>
    where
        KF: Fn(&[u8]) -> K,
        VF: Fn(&[u8]) -> V,
    {
        let key = MDB_val::null();
        let val = MDB_val::null();
        // SAFETY: only passing valid op
        unsafe { self.read(key, val, MDB_NEXT, key_reader, val_reader) }
    }

    pub fn prev<K, V, KF, VF>(&mut self, key_reader: KF, val_reader: VF) -> Result<Option<(K, V)>>
    where
        KF: Fn(&[u8]) -> K,
        VF: Fn(&[u8]) -> V,
    {
        let key = MDB_val::null();
        let val = MDB_val::null();
        // SAFETY: only passing valid op
        unsafe { self.read(key, val, MDB_PREV, key_reader, val_reader) }
    }

    /// SAFETY: See note on [get].  Concern noted on [Txn::get_unsafe] is avoided by immediately
    /// copying the data pointed to by the [mdb_cursor_get] return value.
    unsafe fn read<K, V, KF, VF>(
        &mut self,
        key: MDB_val,
        val: MDB_val,
        op: c_uint,
        key_reader: KF,
        val_reader: VF,
    ) -> Result<Option<(K, V)>>
    where
        KF: Fn(&[u8]) -> K,
        VF: Fn(&[u8]) -> V,
    {
        match self.get(key, val, op) {
            Ok(Some((key, val))) => Ok(Some((key_reader(key), val_reader(val)))),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// SAFETY: It's unclear how [mdb_cursor_get] reacts to invalid op.
    /// Also see note on [Txn::get_unsafe].
    unsafe fn get(
        &mut self,
        mut key: MDB_val,
        mut val: MDB_val,
        op: c_uint,
    ) -> Result<Option<(&'a [u8], &'a [u8])>> {
        match mdb_cursor_get(self.cursor, &mut key, &mut val, op) {
            MDB_SUCCESS => Ok(Some((key.as_slice(self.txn), val.as_slice(self.txn)))),
            MDB_NOTFOUND => Ok(None),
            err_code => Err(error(err_code)),
        }
    }
}

impl Drop for Cursor<'_> {
    fn drop(&mut self) {
        unsafe { mdb_cursor_close(self.cursor) }
    }
}

impl MDB_val {
    fn null() -> Self {
        Self {
            mv_size: 0,
            mv_data: std::ptr::null_mut(),
        }
    }

    /// SAFETY: Simple wrapper around [std::slice::from_raw_parts]; read its documentation,
    /// substituting `self.mv_data` for `data` and `self.mv_size` for `len`.
    unsafe fn as_slice<'a>(&self, _txn_to_reference: &'a Txn) -> &'a [u8] {
        assert!(!self.mv_data.is_null());
        std::slice::from_raw_parts(self.mv_data as *const u8, self.mv_size as usize)
    }
}

impl From<&mut [u8]> for MDB_val {
    fn from(data: &mut [u8]) -> Self {
        Self {
            mv_size: data.len(),
            mv_data: data.as_mut_ptr() as *mut c_void,
        }
    }
}

/// SAFETY: Unclear how [mdb_strerror] reacts to out of range error code, so
/// callers must avoid passing any value not returned by LMDB functions.
unsafe fn error(error_code: c_int) -> Error {
    let err: *const c_char = mdb_strerror(error_code);
    if err.is_null() {
        Error::new(format!(
            "mdb_strerror({}) returned null pointer",
            error_code
        ))
    } else {
        std::str::from_utf8(std::ffi::CStr::from_ptr(err).to_bytes()).map_or_else(
            |e| {
                Error::describe(
                    e,
                    format_args!("mdb_strerror({}) returned non-UTF-8", error_code),
                )
            },
            Error::new,
        )
    }
}

/// SAFETY: As unsafe as [error].
unsafe fn result(status: c_int) -> Result<()> {
    if status == MDB_SUCCESS {
        Ok(())
    } else {
        Err(error(status))
    }
}

mod txn {
    use super::*;

    /// SAFETY: It's unclear how [mdb_txn_begin] reacts to invalid flags.
    pub unsafe fn begin(env: *mut MDB_env, flags: c_uint) -> Result<*mut MDB_txn> {
        let mut txn: *mut MDB_txn = std::ptr::null_mut();
        result(mdb_txn_begin(env, std::ptr::null_mut(), flags, &mut txn))?;
        Ok(txn)
    }
}
