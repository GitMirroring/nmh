// TODO generate from C headers
// looked into bindgen but it's heavy-weight - our needs are so trivial

pub use std::os::raw::{c_char, c_int, c_uchar, c_uint, c_void};

pub type SaslMessageType = c_uint;
pub const NETSEC_SASL_START: SaslMessageType = 0;
pub const NETSEC_SASL_READ: SaslMessageType = 1;
pub const NETSEC_SASL_WRITE: SaslMessageType = 2;
pub const NETSEC_SASL_FINISH: SaslMessageType = 3;
pub const NETSEC_SASL_CANCEL: SaslMessageType = 4;

pub type NetsecSaslCallback = Option<
    unsafe extern "C" fn(
        mtype: SaslMessageType,
        indata: *const c_uchar,
        indatasize: c_uint,
        outdata: *mut *mut c_uchar,
        outdatasize: *mut c_uint,
        context: *mut c_void,
        errstr: *mut *mut c_char,
    ) -> c_int,
>;
pub type NetsecSnoopCallback = Option<
    unsafe extern "C" fn(
        ns_context: *mut netsec_context,
        string: *const c_char,
        len: usize,
        context: *mut c_void,
    ),
>;

#[repr(C)]
pub struct node {
    pub n_name: *mut c_char,
    pub n_field: *mut c_char,
    pub n_context: c_char,
    pub n_next: *mut node,
}

#[repr(C)]
pub struct netsec_context([u8; 0]);

extern "C" {
    pub static mut m_defs: *mut node;

    pub fn nmh_init(argv0: *const c_char, read_context: c_int, check_version: c_int) -> c_int;
    pub fn context_find(str: *const c_char) -> *mut c_char;

    pub fn client(
        server: *const c_char,
        service: *const c_char,
        response: *mut c_char,
        len_response: c_int,
        debug: c_int,
    ) -> c_int;

    pub fn lkopendata(
        file: *const c_char,
        access: c_int,
        mode: libc::mode_t,
        failed_to_lock: *mut c_int,
    ) -> c_int;
    pub fn lkclosedata(fd: c_int, name: *const c_char) -> c_int;

    pub fn writeBase64raw(input: *const c_uchar, length: usize, output: *mut c_uchar) -> c_int;

    pub fn dtimenow(alpha_timezone: c_int) -> *mut c_char;

    pub fn netsec_init() -> *mut netsec_context;

    pub fn netsec_shutdown(ns_context: *mut netsec_context);

    pub fn netsec_set_fd(ns_context: *mut netsec_context, readfd: c_int, writefd: c_int);

    pub fn netsec_set_userid(ns_context: *mut netsec_context, userid: *const c_char);

    pub fn netsec_set_hostname(ns_context: *mut netsec_context, hostname: *const c_char);

    pub fn netsec_set_snoop(ns_context: *mut netsec_context, snoop: c_int);

    pub fn netsec_set_snoop_callback(
        ns_context: *mut netsec_context,
        callback: NetsecSnoopCallback,
        context: *mut c_void,
    );

    pub fn netsec_b64_snoop_decoder(
        ns_context: *mut netsec_context,
        string: *const c_char,
        len: usize,
        context: *mut c_void,
    );

    pub fn netsec_set_timeout(ns_context: *mut netsec_context, timeout: c_int);

    pub fn netsec_readline(
        ns_context: *mut netsec_context,
        length: *mut usize,
        errstr: *mut *mut c_char,
    ) -> *mut c_char;

    pub fn netsec_read(
        ns_context: *mut netsec_context,
        buffer: *mut c_void,
        size: usize,
        errstr: *mut *mut c_char,
    ) -> isize;

    pub fn netsec_write(
        ns_context: *mut netsec_context,
        buffer: *const c_void,
        size: usize,
        errstr: *mut *mut c_char,
    ) -> c_int;

    pub fn netsec_flush(ns_context: *mut netsec_context, errstr: *mut *mut c_char) -> c_int;

    pub fn netsec_set_sasl_params(
        ns_context: *mut netsec_context,
        service: *const c_char,
        mechanism: *const c_char,
        callback: NetsecSaslCallback,
        context: *mut c_void,
        errstr: *mut *mut c_char,
    ) -> c_int;

    pub fn netsec_negotiate_sasl(
        ns_context: *mut netsec_context,
        mechlist: *const c_char,
        errstr: *mut *mut c_char,
    ) -> c_int;

    pub fn netsec_get_sasl_mechanism(ns_context: *mut netsec_context) -> *mut c_char;

    pub fn netsec_set_oauth_service(
        ns_context: *mut netsec_context,
        service: *const c_char,
    ) -> c_int;

    pub fn netsec_set_tls(
        context: *mut netsec_context,
        tls: c_int,
        noverify: c_int,
        errstr: *mut *mut c_char,
    ) -> c_int;

    pub fn netsec_negotiate_tls(ns_context: *mut netsec_context, errstr: *mut *mut c_char)
        -> c_int;
}
