// TODO generate from C headers
// looked into bindgen but it's heavy-weight - our needs are so trivial

#![allow(non_camel_case_types)]

use std::os::raw::{c_char, c_int, c_uint, c_void};

////////////////////////////////////////////////////////////////////////////////////////////////////
// errors

pub const MDB_SUCCESS: c_int = 0;
pub const MDB_NOTFOUND: c_int = -30798;

extern "C" {
    #[must_use]
    pub fn mdb_strerror(err: c_int) -> *const c_char;
}

////////////////////////////////////////////////////////////////////////////////////////////////////
// MDB_env

#[repr(C)]
pub struct MDB_env([u8; 0]);

type mdb_mode_t = libc::mode_t;

extern "C" {
    #[must_use]
    pub fn mdb_env_create(env: *mut *mut MDB_env) -> c_int;
    #[must_use]
    pub fn mdb_env_set_mapsize(env: *mut MDB_env, size: usize) -> c_int;
    #[must_use]
    pub fn mdb_env_set_maxdbs(env: *mut MDB_env, dbi: MDB_dbi) -> c_int;

    #[must_use]
    pub fn mdb_env_open(
        env: *mut MDB_env,
        path: *const c_char,
        flags: c_uint,
        mode: mdb_mode_t,
    ) -> c_int;

    pub fn mdb_env_close(env: *mut MDB_env);
}

////////////////////////////////////////////////////////////////////////////////////////////////////
// MDB_dbi

pub type MDB_dbi = c_uint;

// flags for mdb_dbi_open
pub const MDB_INTEGERKEY: c_uint = 8;
pub const MDB_CREATE: c_uint = 262144;

extern "C" {
    #[must_use]
    pub fn mdb_dbi_open(
        txn: *mut MDB_txn,
        name: *const c_char,
        flags: c_uint,
        dbi: *mut MDB_dbi,
    ) -> c_int;
}

////////////////////////////////////////////////////////////////////////////////////////////////////
// MDB_val

#[repr(C)]
pub struct MDB_val {
    pub mv_size: usize,
    pub mv_data: *mut c_void,
}

////////////////////////////////////////////////////////////////////////////////////////////////////
// MDB_txn

#[repr(C)]
pub struct MDB_txn([u8; 0]);

// flags for mdb_txn_begin
pub const MDB_RDONLY: c_uint = 131072;

// flags for mdb_put
pub const MDB_NOOVERWRITE: c_uint = 0x10;

extern "C" {
    #[must_use]
    pub fn mdb_txn_begin(
        env: *mut MDB_env,
        parent: *mut MDB_txn,
        flags: c_uint,
        txn: *mut *mut MDB_txn,
    ) -> c_int;

    #[must_use]
    pub fn mdb_put(
        txn: *mut MDB_txn,
        dbi: MDB_dbi,
        key: *mut MDB_val,
        data: *mut MDB_val,
        flags: c_uint,
    ) -> c_int;

    #[must_use]
    pub fn mdb_get(txn: *mut MDB_txn, dbi: MDB_dbi, key: *mut MDB_val, data: *mut MDB_val)
        -> c_int;

    #[must_use]
    pub fn mdb_del(txn: *mut MDB_txn, dbi: MDB_dbi, key: *mut MDB_val, data: *mut MDB_val)
        -> c_int;

    #[must_use]
    pub fn mdb_txn_commit(txn: *mut MDB_txn) -> c_int;

    pub fn mdb_txn_abort(txn: *mut MDB_txn);
}

////////////////////////////////////////////////////////////////////////////////////////////////////
// MDB_cursor

#[repr(C)]
pub struct MDB_cursor([u8; 0]);

type MDB_cursor_op = u32;
pub const MDB_LAST: MDB_cursor_op = 6;
pub const MDB_NEXT: MDB_cursor_op = 8;
pub const MDB_PREV: MDB_cursor_op = 12;
pub const MDB_SET_RANGE: MDB_cursor_op = 17;

extern "C" {
    #[must_use]
    pub fn mdb_cursor_open(txn: *mut MDB_txn, dbi: MDB_dbi, cursor: *mut *mut MDB_cursor) -> c_int;

    #[must_use]
    pub fn mdb_cursor_get(
        cursor: *mut MDB_cursor,
        key: *mut MDB_val,
        data: *mut MDB_val,
        op: MDB_cursor_op,
    ) -> c_int;

    pub fn mdb_cursor_close(cursor: *mut MDB_cursor);
}
