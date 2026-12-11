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

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
// use async_lock::RwLock;
use perspective_client::Session;
use perspective_server::{LocalSession, SessionHandler};
use pollster::FutureExt;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedBytes;
use pyo3::types::{PyAny, PyBytes, PyList};

use crate::py_err::PyPerspectiveError;

/// The default `max_queue_bytes` of a pull-based [`PySession`].
pub(crate) const DEFAULT_MAX_QUEUE_BYTES: usize = 256 * 1024 * 1024;

type SharedSession = Arc<std::sync::RwLock<Option<LocalSession>>>;

#[pyclass(skip_from_py_object, module = "perspective")]
#[derive(Clone)]
pub struct PySession {
    pub(crate) session: SharedSession,
    pub(crate) queue: Option<SessionQueue>,
}

/// The request and response queues of a pull-based [`PySession`].
#[derive(Clone)]
pub(crate) struct SessionQueue {
    #[cfg(not(target_os = "emscripten"))]
    requests: Arc<Mutex<Option<UnboundedSender<PyBackedBytes>>>>,
    responses: Arc<async_lock::Mutex<UnboundedReceiver<Vec<u8>>>>,
    state: Arc<QueueState>,
}

struct QueueState {
    queued: AtomicUsize,
    max_queued: usize,
    error: Mutex<Option<String>>,
}

impl QueueState {
    fn check(&self) -> PyResult<()> {
        match self.error.lock().map(|error| error.clone()) {
            Ok(None) => Ok(()),
            Ok(Some(message)) => Err(PyPerspectiveError::new_err(message)),
            Err(_) => Err(PyValueError::new_err("Internal lock error")),
        }
    }
}

/// A [`SessionHandler`] which queues responses for [`PySession::recv`]
/// without the GIL.
#[derive(Clone)]
pub(crate) struct PyConnectionQueue {
    sender: UnboundedSender<Vec<u8>>,
    state: Arc<QueueState>,
}

impl PyConnectionQueue {
    fn fail(&self, message: String) {
        if let Ok(mut error) = self.state.error.lock() {
            error.get_or_insert(message);
        }

        self.sender.close_channel();
    }
}

impl SessionHandler for PyConnectionQueue {
    async fn send_response<'a>(
        &'a mut self,
        msg: &'a [u8],
    ) -> Result<(), perspective_server::ServerError> {
        let queued = self.state.queued.fetch_add(msg.len(), Ordering::AcqRel) + msg.len();
        if queued > self.state.max_queued && queued != msg.len() {
            self.fail(format!(
                "Session exceeded `max_queue_bytes` ({} bytes)",
                self.state.max_queued
            ));
        } else {
            let _ = self.sender.unbounded_send(msg.to_vec());
        }

        Ok(())
    }
}

fn handle_queued_request(session: &SharedSession, request: &[u8]) -> Result<(), String> {
    let lock = session
        .read()
        .map_err(|_| "Internal lock error".to_string())?;

    match lock.as_ref() {
        Some(session) => session
            .handle_request(request)
            .block_on()
            .map_err(|e| format!("{e}")),
        None => Ok(()),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn spawn_request_worker(
    session: SharedSession,
    connection: PyConnectionQueue,
) -> UnboundedSender<PyBackedBytes> {
    let (sender, mut requests) = unbounded::<PyBackedBytes>();
    pyo3_async_runtimes::tokio::get_runtime().spawn(async move {
        while let Some(request) = requests.next().await {
            let session = session.clone();
            let result =
                tokio::task::spawn_blocking(move || handle_queued_request(&session, &request))
                    .await;

            if let Err(message) = result.map_err(|e| e.to_string()).and_then(|x| x) {
                connection.fail(message);
            }
        }

        let _ = tokio::task::spawn_blocking(move || {
            let taken = session.write().ok().and_then(|mut lock| lock.take());
            if let Some(session) = taken {
                session.close().block_on();
            }
        })
        .await;
    });

    sender
}

impl PySession {
    /// Create a pull-based [`PySession`] whose queued responses may not exceed
    /// `max_queued` bytes.
    pub(crate) fn new_queued(server: &perspective_server::Server, max_queued: usize) -> Self {
        let (sender, receiver) = unbounded();
        let state = Arc::new(QueueState {
            queued: AtomicUsize::new(0),
            max_queued,
            error: Mutex::default(),
        });

        let connection = PyConnectionQueue {
            sender,
            state: state.clone(),
        };

        let session = Arc::new(std::sync::RwLock::new(Some(
            server.new_session(connection.clone()).block_on(),
        )));

        let queue = SessionQueue {
            #[cfg(not(target_os = "emscripten"))]
            requests: Arc::new(Mutex::new(Some(spawn_request_worker(
                session.clone(),
                connection,
            )))),
            responses: Arc::new(async_lock::Mutex::new(receiver)),
            state,
        };

        Self {
            session,
            queue: Some(queue),
        }
    }

    fn queue(&self) -> PyResult<&SessionQueue> {
        self.queue.as_ref().ok_or_else(|| {
            PyValueError::new_err("Session was created with a `response_cb` and has no queue")
        })
    }
}

#[cfg(not(target_os = "emscripten"))]
fn deleted_error(session: &SharedSession) -> PyErr {
    PyValueError::new_err(format!("Session {session:?} already deleted"))
}

#[derive(Clone)]
pub struct PyConnectionSync(pub Arc<Py<PyAny>>);

impl SessionHandler for PyConnectionSync {
    async fn send_response<'a>(
        &'a mut self,
        msg: &'a [u8],
    ) -> Result<(), perspective_server::ServerError> {
        Python::attach(move |py| {
            self.0
                .call1(py, (PyBytes::new(py, msg),))
                .map(|_| ())
                .map_err(perspective_server::ServerError::from)
        })?;
        Ok(())
    }
}

impl PySession {
    fn with_session<F, G>(&self, f_ctx: F) -> PyResult<G>
    where
        F: Fn(&LocalSession) -> G,
    {
        let lock = self
            .session
            .read()
            .map_err(|_| PyValueError::new_err("Internal lock error"))?;

        let val = lock.as_ref().ok_or_else(|| {
            PyValueError::new_err(format!("Session {:?} already deleted", self.session))
        })?;

        Ok(f_ctx(val))
    }
}

#[allow(non_local_definitions)]
#[pymethods]
impl PySession {
    pub fn handle_request(&self, py: Python<'_>, data: Vec<u8>) -> PyResult<()> {
        py.detach(|| {
            self.with_session(|session| {
                session
                    .handle_request(&data)
                    .block_on()
                    .map_err(|e| PyValueError::new_err(format!("{e}")))
            })
        })?
    }

    /// Queue a request on this pull-based session, to be processed in order
    /// off the calling thread.
    #[cfg(not(target_os = "emscripten"))]
    pub fn submit(&self, request: PyBackedBytes) -> PyResult<()> {
        self.queue()?
            .requests
            .lock()
            .map_err(|_| PyValueError::new_err("Internal lock error"))?
            .as_ref()
            .ok_or_else(|| deleted_error(&self.session))?
            .unbounded_send(request)
            .map_err(|_| deleted_error(&self.session))
    }

    /// Process a request on this pull-based session.
    #[cfg(target_os = "emscripten")]
    pub fn submit(&self, py: Python<'_>, request: PyBackedBytes) -> PyResult<()> {
        self.queue()?;
        py.detach(|| handle_queued_request(&self.session, &request))
            .map_err(PyValueError::new_err)
    }

    /// Wait for this pull-based session's next batch of responses, or `None`
    /// once it is closed.
    pub async fn recv(&self) -> PyResult<Option<Py<PyList>>> {
        let queue = self.queue()?.clone();
        let mut responses = queue.responses.lock().await;
        let first = responses.next().await;
        queue.state.check()?;
        let Some(first) = first else {
            return Ok(None);
        };

        let mut batch = vec![first];
        while let Ok(response) = responses.try_recv() {
            batch.push(response);
        }

        queue
            .state
            .queued
            .fetch_sub(batch.iter().map(Vec::len).sum(), Ordering::AcqRel);

        Python::attach(|py| {
            Ok(Some(
                PyList::new(py, batch.iter().map(|x| PyBytes::new(py, x)))?.unbind(),
            ))
        })
    }

    pub fn close(&self, py: Python<'_>) -> PyResult<()> {
        #[cfg(not(target_os = "emscripten"))]
        if let Some(queue) = &self.queue {
            return queue
                .requests
                .lock()
                .map_err(|_| PyValueError::new_err("Internal lock error"))?
                .take()
                .map(drop)
                .ok_or_else(|| deleted_error(&self.session));
        }

        let z = py.detach(|| {
            let lock = self
                .session
                .write()
                .map_err(|_| PyValueError::new_err("Internal lock error"));

            if let Ok(mut lock) = lock {
                lock.take()
            } else {
                None
            }
        });

        z.ok_or_else(|| {
            PyValueError::new_err(format!("Session {:?} already deleted", self.session))
        })?
        .close()
        .block_on();

        Ok(())
    }
}
