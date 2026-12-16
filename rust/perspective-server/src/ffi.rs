// ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
// ┃ ██████ ██████ ██████       █      █      █      █      █ █▄  ▀███ █       ┃
// ┃ ▄▄▄▄▄█ █▄▄▄▄▄ ▄▄▄▄▄█  ▀▀▀▀▀█▀▀▀▀▀ █ ▀▀▀▀▀█ ████████▌▐███ ███▄  ▀█ █ ▀▀▀▀▀ ┃
// ┃ █▀▀▀▀▀ █▀▀▀▀▀ █▀██▀▀ ▄▄▄▄▄ █ ▄▄▄▄▄█ ▄▄▄▄▄█ ████████▌▐███ █████▄   █ ▄▄▄▄▄ ┃
// ┃ █      ██████ █  ▀█▄       █ ██████      █      ███▌▐███ ███████▄ █       ┃
// ┣━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┫
// ┃ Copyright (c) 2017, the Perspective Authors.                              ┃
// ┃ ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ ┃
// ┃ This file is part of the Perspective library, distributed under the terms ┃
// ┃ of the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). ┃
// ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, RwLock};

/// When a [`Server`] applies the updates it has accepted.
#[repr(u32)]
#[derive(Clone, Copy)]
pub enum UpdateMode {
    /// Only in [`Server::poll`].
    OnPoll = 1,
    /// Before the request which made them returns.
    Immediately = 2,
}

/// Takes ownership of a copy of a response, and must neither block nor call
/// back into the [`Server`].
pub type ResponseQueue = Arc<dyn Fn(&[u8]) + Send + Sync>;

type ResponseQueues = RwLock<HashMap<u32, ResponseQueue>>;

type EnqueueResponse = extern "C" fn(*mut c_void, u32, *const u8, usize) -> bool;

extern "C" fn enqueue_response(
    queues: *mut c_void,
    client_id: u32,
    data: *const u8,
    len: usize,
) -> bool {
    let queues = unsafe { &*(queues as *const ResponseQueues) };
    let queue = queues
        .read()
        .unwrap_or_else(|x| x.into_inner())
        .get(&client_id)
        .cloned();

    match queue {
        Some(queue) => {
            queue(if len == 0 {
                &[]
            } else {
                unsafe { std::slice::from_raw_parts(data, len) }
            });

            true
        },
        None => false,
    }
}

#[repr(C, packed)]
pub struct CppResponse {
    data_ptr: usize,
    length: u32,
    client_id: u32,
}

#[repr(C, packed)]
pub struct CppResponseBatch {
    length: u32,
    entries_ptr: usize,
}

unsafe extern "C" {
    fn psp_alloc(size: usize) -> *mut u8;
    fn psp_free(ptr: *const u8);
    fn psp_new_server(
        update_mode: UpdateMode,
        identity_ptr: *const u8,
        identity_len: usize,
    ) -> *const u8;
    fn psp_set_response_sink(server: *const u8, enqueue: EnqueueResponse, queues: *mut c_void);
    fn psp_new_session(server: *const u8) -> u32;
    fn psp_delete_server(server: *const u8);
    fn psp_handle_request(
        server: *const u8,
        client_id: u32,
        buffer_ptr: *const u8,
        buffer_len: usize,
    ) -> ResponseBatch;
    fn psp_poll(server: *const u8) -> ResponseBatch;
    fn psp_close_session(server: *const u8, client_id: u32);
    fn psp_num_cpus() -> i32;
    fn psp_set_num_cpus(num_cpus: i32);
}

/// Returns the number of threads the internal threadpool will use.
pub fn num_cpus() -> i32 {
    unsafe { psp_num_cpus() }
}

/// Set the number of threads the internal threadpool will use. Can also be set
/// with `NUM_OMP_THREADS` environment variable.
pub fn set_num_cpus(num_cpus: i32) {
    unsafe { psp_set_num_cpus(num_cpus) }
}

pub struct Response(*const CppResponse);

impl Response {
    pub fn msg(&self) -> &[u8] {
        let resp = unsafe { &*self.0 };
        let data_ptr = resp.data_ptr as *const u8;
        let len = resp.length as usize;
        unsafe { std::slice::from_raw_parts(data_ptr, len) }
    }

    pub fn client_id(&self) -> u32 {
        let resp = unsafe { &*self.0 };
        resp.client_id
    }
}

impl Drop for Response {
    fn drop(&mut self) {
        unsafe {
            let resp = &*self.0;
            psp_free(resp.data_ptr as *const u8);
        }
    }
}

#[repr(transparent)]
pub struct ResponseBatch(*const CppResponseBatch);

impl ResponseBatch {
    pub fn size(&self) -> usize {
        let batch = unsafe { &*self.0 };
        batch.length as usize
    }

    pub fn iter_responses(&self) -> impl Iterator<Item = Response> + Send + Sync {
        let batch = unsafe { &*self.0 };
        let num_responses = batch.length;
        (0..num_responses).map(move |idx| {
            let entries_ptr = batch.entries_ptr as *const CppResponse;
            Response(unsafe { entries_ptr.offset(idx as isize) })
        })
    }
}

impl Drop for ResponseBatch {
    fn drop(&mut self) {
        unsafe {
            let batch = &*self.0;
            psp_free(batch.entries_ptr as *const u8);
            psp_free(self.0 as *const u8)
        }
    }
}

pub struct Request(*const u8, usize);

impl From<&[u8]> for Request {
    fn from(value: &[u8]) -> Self {
        let len = value.len();
        let ptr = unsafe { psp_alloc(len) };
        unsafe { std::ptr::copy(std::ptr::addr_of!(value[0]), ptr, len) };
        Request(ptr, len)
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        unsafe {
            psp_free(self.0);
        };
    }
}

pub struct Server {
    server: *const u8,
    queues: Arc<ResponseQueues>,
}

impl Server {
    /// `identity` is a serialized `GetFeaturesResp` of this server's
    /// handshake fields.
    pub fn new(update_mode: UpdateMode, identity: &[u8]) -> Self {
        let queues = Arc::<ResponseQueues>::default();
        let server = unsafe { psp_new_server(update_mode, identity.as_ptr(), identity.len()) };
        let context = Arc::as_ptr(&queues) as *mut c_void;
        unsafe { psp_set_response_sink(server, enqueue_response, context) };
        Server { server, queues }
    }

    pub fn new_session(&self) -> u32 {
        unsafe { psp_new_session(self.server) }
    }

    /// Send `session_id`'s responses to `queue` as they are produced, instead
    /// of returning them in a [`ResponseBatch`].
    pub fn set_response_queue(&self, session_id: u32, queue: ResponseQueue) {
        self.queues
            .write()
            .unwrap_or_else(|x| x.into_inner())
            .insert(session_id, queue);
    }

    pub fn handle_request(&self, client_id: u32, request: &Request) -> ResponseBatch {
        unsafe { psp_handle_request(self.server, client_id, request.0, request.1) }
    }

    pub fn poll(&self) -> ResponseBatch {
        unsafe { psp_poll(self.server) }
    }

    pub fn close_session(&self, session_id: u32) {
        unsafe { psp_close_session(self.server, session_id) }
        self.queues
            .write()
            .unwrap_or_else(|x| x.into_inner())
            .remove(&session_id);
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        unsafe { psp_delete_server(self.server) }
    }
}

// These types' thread safety is enforced on the C++ side, free-hand.
unsafe impl Send for Server {}
unsafe impl Sync for Server {}

unsafe impl Send for Request {}
unsafe impl Sync for Request {}

unsafe impl Send for ResponseBatch {}
unsafe impl Sync for ResponseBatch {}

unsafe impl Send for Response {}
unsafe impl Sync for Response {}
