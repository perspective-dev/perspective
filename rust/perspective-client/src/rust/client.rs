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
use std::error::Error;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_lock::{Mutex, RwLock};
use futures::Future;
use futures::future::{BoxFuture, LocalBoxFuture, join_all};
use prost::Message;
use serde::{Deserialize, Serialize};

use crate::config::GroupRollupMode;
use crate::handshake::{Begin, ClientInitOptions, ClientMetadata, Handshake, PendingHandshake};
use crate::proto::request::ClientReq;
use crate::proto::response::ClientResp;
use crate::proto::{
    ColumnType, GetFeaturesReq, GetFeaturesResp, GetHostedTablesReq, GetHostedTablesResp,
    HostedTable, JoinType, MakeJoinTableReq, MakeTableReq, RemoveHostedTablesUpdateReq, Request,
    Response, ServerError, ServerMetadata, ServerSystemInfoReq, StatusCode, TableMetadata,
};
use crate::table::{
    JoinOptions, Table, TableIndex, TableInitOptions, TableOptions, ViewBinding, normalize_metadata,
};
use crate::table_data::{TableData, UpdateData};
use crate::table_ref::TableRef;
use crate::utils::*;
use crate::view::{OnRemoveData, OnUpdateData, View, ViewWindow};
use crate::{OnUpdateMode, OnUpdateOptions, asyncfn, clone};

/// Metadata about the engine runtime (such as total heap utilization).
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(rename = "SystemInfo")]
pub struct SystemInfo<T = u64> {
    /// Total available bytes for allocation on the [`Server`].
    pub heap_size: T,

    /// Bytes allocated for use on the [`Server`].
    pub used_size: T,

    /// Wall-clock time spent processing requests on the [`Server`], in
    /// milliseconds (estimated). This does not properly account for the
    /// internal thread pool (which enables column-parallel processing of
    /// individual requests).
    pub cpu_time: u32,

    /// Milliseconds since internal CPU time accumulator was reset.
    pub cpu_time_epoch: u32,

    /// Timestamp (POSIX) this request was made. This field may be omitted
    /// for wasm due to `perspective-client` lacking a dependency on
    /// `wasm_bindgen`.
    pub timestamp: Option<T>,

    /// Total available bytes for allocation on the [`Client`]. This is only
    /// available if `trace-allocator` is enabled.
    pub client_heap: Option<T>,

    /// Bytes allocated for use on the [`Client`].  This is only
    /// available if `trace-allocator` is enabled.
    pub client_used: Option<T>,
}

impl<U: Copy + 'static> SystemInfo<U> {
    /// Convert the numeric representation for `T` to something else, which is
    /// useful for JavaScript where there is no `u64` native type.
    pub fn cast<T: Copy + 'static>(&self) -> SystemInfo<T>
    where
        U: num_traits::AsPrimitive<T>,
    {
        SystemInfo {
            heap_size: self.heap_size.as_(),
            used_size: self.used_size.as_(),
            cpu_time: self.cpu_time,
            cpu_time_epoch: self.cpu_time_epoch,
            timestamp: self.timestamp.map(|x| x.as_()),
            client_heap: self.client_heap.map(|x| x.as_()),
            client_used: self.client_used.map(|x| x.as_()),
        }
    }
}

/// Metadata about what features are supported by the `Server` to which this
/// [`Client`] connects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Features(Arc<GetFeaturesResp>);

impl Features {
    pub fn get_group_rollup_modes(&self) -> Vec<crate::config::GroupRollupMode> {
        self.group_rollup_mode
            .iter()
            .map(|x| {
                crate::config::GroupRollupMode::from(
                    crate::proto::GroupRollupMode::try_from(*x).unwrap(),
                )
            })
            .collect::<Vec<_>>()
    }

    /// Unlike [`Features::get_group_rollup_modes`], an empty feature list
    /// resolves to `[Flat]` rather than "no constraint" - servers predating
    /// (or not implementing) split rollup can only produce leaf columns, so
    /// absence must not offer the `Rollup` option.
    pub fn get_split_rollup_modes(&self) -> Vec<crate::config::SplitRollupMode> {
        if self.split_rollup_mode.is_empty() {
            return vec![crate::config::SplitRollupMode::Flat];
        }

        self.split_rollup_mode
            .iter()
            .map(|x| {
                crate::config::SplitRollupMode::from(
                    crate::proto::SplitRollupMode::try_from(*x).unwrap(),
                )
            })
            .collect::<Vec<_>>()
    }
}

impl Deref for Features {
    type Target = GetFeaturesResp;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl GetFeaturesResp {
    pub fn default_op(&self, col_type: ColumnType) -> Option<&str> {
        self.filter_ops
            .get(&(col_type as u32))?
            .options
            .first()
            .map(|x| x.as_str())
    }

    /// The window aggregates this server supports for a `col_type` SOURCE
    /// column, in the server's declared (menu) order.
    pub fn get_window_aggregates(
        &self,
        col_type: ColumnType,
    ) -> Vec<crate::proto::WindowAggregateArgs> {
        self.window_aggregates
            .get(&(col_type as u32))
            .map(|x| x.options.clone())
            .unwrap_or_default()
    }

    /// Whether this server supports window columns at all - the
    /// `window_aggregates` declaration is the single source of truth.
    pub fn has_window_aggregates(&self) -> bool {
        self.window_aggregates
            .values()
            .any(|x| !x.options.is_empty())
    }
}

type Box2Fn<I, J, O> = Box<dyn Fn(I, J) -> O + Send + Sync + 'static>;

type Subscriptions<C> = Arc<RwLock<HashMap<u32, C>>>;
type UpdateCallback =
    Arc<dyn Fn(Response) -> BoxFuture<'static, Result<(), ClientError>> + Send + Sync + 'static>;
type OnErrorCallback =
    Box2Fn<ClientError, Option<ReconnectCallback>, BoxFuture<'static, Result<(), ClientError>>>;

type OnceCallback = Box<dyn FnOnce(Response) -> ClientResult<()> + Send + Sync + 'static>;
type SendCallback = Arc<
    dyn for<'a> Fn(&'a Request) -> BoxFuture<'a, Result<(), Box<dyn Error + Send + Sync>>>
        + Send
        + Sync
        + 'static,
>;

/// The client-side representation of a connection to a `Server`.
pub trait ClientHandler: Clone + Send + Sync + 'static {
    fn send_request(
        &self,
        msg: Vec<u8>,
    ) -> impl Future<Output = Result<(), Box<dyn Error + Send + Sync>>> + Send;
}

static CLIENT_ID_GEN: AtomicU32 = AtomicU32::new(1);

/// The header of a [`Response`], decodable when the rest of it is not.
#[derive(Clone, PartialEq, prost::Message)]
struct ResponseEnvelope {
    #[prost(uint32, tag = "1")]
    msg_id: u32,
}

/// The type of the `reconnect` parameter passed to [`Client::handle_error`},
/// and to the callback closure of [`Client::on_error`].
///
/// Calling this function from a [`Client::on_error`] closure should run the
/// (implementation specific) client reconnect logic, e.g. rebindign a
/// websocket.
#[derive(Clone)]
#[allow(clippy::type_complexity)]
pub struct ReconnectCallback(
    Arc<dyn Fn() -> LocalBoxFuture<'static, Result<(), Box<dyn Error>>> + Send + Sync>,
);

impl Deref for ReconnectCallback {
    type Target = dyn Fn() -> LocalBoxFuture<'static, Result<(), Box<dyn Error>>> + Send + Sync;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl ReconnectCallback {
    pub fn new(
        f: impl Fn() -> LocalBoxFuture<'static, Result<(), Box<dyn Error>>> + Send + Sync + 'static,
    ) -> Self {
        ReconnectCallback(Arc::new(f))
    }
}

/// Whether a [`Client`] can currently reach its `Server`.
#[derive(Clone)]
pub enum Connection {
    Open,
    Lost {
        error: ClientError,
        reconnect: Option<ReconnectCallback>,
    },
}

impl Connection {
    /// Whether requests can be sent.
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open)
    }
}

/// Options for [`Client::on_hosted_tables_update`].
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct HostedTablesUpdateOptions {
    /// Whether each notification carries the hosted [`Table`]s with their
    /// [`TableMetadata`], which keeps this [`Client`]'s cache of it current.
    #[serde(default)]
    pub metadata: bool,
}

/// The hosted [`Table`]s of a [`Client`]'s last metadata-carrying listing,
/// replaced whole, and the lock that serializes refreshing it.
#[derive(Clone, Default)]
struct HostedSnapshot {
    tables: Arc<std::sync::Mutex<Option<Arc<Vec<HostedTable>>>>>,
    refresh: Arc<Mutex<()>>,
}

impl HostedSnapshot {
    fn get(&self) -> Option<Arc<Vec<HostedTable>>> {
        self.tables
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .clone()
    }

    fn set(&self, tables: Option<Arc<Vec<HostedTable>>>) {
        *self.tables.lock().unwrap_or_else(|x| x.into_inner()) = tables;
    }
}

fn same_names(left: &[HostedTable], right: &[HostedTable]) -> bool {
    let names = |x: &[HostedTable]| {
        x.iter()
            .map(|x| x.entity_id.clone())
            .collect::<std::collections::BTreeSet<_>>()
    };

    left.len() == right.len() && names(left) == names(right)
}

/// An instance of a [`Client`] is a connection to a single
/// `perspective_server::Server`, whether locally in-memory or remote over some
/// transport like a WebSocket.
#[derive(Clone)]
pub struct Client {
    name: Arc<str>,
    metadata: Arc<ClientMetadata>,
    handshake: Handshake,
    hosted: HostedSnapshot,
    untitled: Arc<std::sync::atomic::AtomicUsize>,
    connection: Arc<std::sync::RwLock<Connection>>,
    send: SendCallback,
    id_gen: IDGen,
    subscriptions_errors: Subscriptions<OnErrorCallback>,
    subscriptions_once: Subscriptions<OnceCallback>,
    subscriptions: Subscriptions<UpdateCallback>,
}

impl PartialEq for Client {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.name, &other.name)
    }
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").finish()
    }
}

impl Client {
    /// Create a new client instance with a closure that handles message
    /// dispatch. See [`Client::new`] for details.
    pub fn new_with_callback<T, U>(
        options: ClientInitOptions,
        send_request: T,
    ) -> ClientResult<Self>
    where
        T: Fn(Vec<u8>) -> U + 'static + Sync + Send,
        U: Future<Output = Result<(), Box<dyn Error + Send + Sync>>> + Send + 'static,
    {
        let name = options
            .name
            .unwrap_or_else(|| format!("client-{}", CLIENT_ID_GEN.fetch_add(1, Ordering::Relaxed)));

        let metadata = options.metadata.unwrap_or_default().normalize();
        let send_request = Arc::new(send_request);
        let send: SendCallback = Arc::new(move |req| {
            let mut bytes: Vec<u8> = Vec::new();
            req.encode(&mut bytes).unwrap();
            let send_request = send_request.clone();
            Box::pin(async move { send_request(bytes).await })
        });

        Ok(Client {
            name: name.into(),
            metadata: Arc::new(metadata),
            handshake: Handshake::default(),
            hosted: HostedSnapshot::default(),
            untitled: Arc::new(std::sync::atomic::AtomicUsize::new(1)),
            connection: Arc::new(std::sync::RwLock::new(Connection::Open)),
            id_gen: IDGen::default(),
            send,
            subscriptions: Subscriptions::default(),
            subscriptions_errors: Arc::default(),
            subscriptions_once: Arc::default(),
        })
    }

    /// Create a new [`Client`] instance with [`ClientHandler`].
    pub fn new<T>(options: ClientInitOptions, client_handler: T) -> ClientResult<Self>
    where
        T: ClientHandler + 'static + Sync + Send,
    {
        Self::new_with_callback(
            options,
            asyncfn!(client_handler, async move |req| {
                client_handler.send_request(req).await
            }),
        )
    }

    pub fn get_name(&self) -> &'_ str {
        &self.name
    }

    /// The [`ClientMetadata`] this [`Client`] was created with.
    pub fn get_metadata(&self) -> &ClientMetadata {
        &self.metadata
    }

    /// The display name of the server this [`Client`] is connected to, from
    /// its handshake.
    pub async fn get_server_name(&self) -> ClientResult<Option<String>> {
        Ok(self.get_features().await?.server_name.clone())
    }

    /// The [`ServerMetadata`] of the server this [`Client`] is connected to,
    /// from its handshake.
    pub async fn get_server_metadata(&self) -> ClientResult<ServerMetadata> {
        Ok(self
            .get_features()
            .await?
            .server_metadata
            .clone()
            .unwrap_or_default())
    }

    /// `error`, wrapped in [`ClientError::VersionMismatch`] when this
    /// connection's handshake showed a server of another `major.minor`.
    pub(crate) fn blame(&self, error: impl Into<ClientError>) -> ClientError {
        let error = error.into();
        match self.handshake.mismatch() {
            Some(server) if !matches!(error, ClientError::VersionMismatch { .. }) => {
                ClientError::VersionMismatch {
                    client: crate::handshake::VERSION.to_owned(),
                    server,
                    error: Box::new(error),
                }
            },
            _ => error,
        }
    }

    /// Register this connection's handshake if it has not been, returning the
    /// `GetFeaturesReq` its caller must send.
    async fn begin_handshake(
        &self,
    ) -> ClientResult<(
        Option<Request>,
        Result<ClientResult<Features>, PendingHandshake>,
    )> {
        let (sender, pending) = match self.handshake.begin() {
            Begin::Done(result) => return Ok((None, Ok(result))),
            Begin::Started(pending) => return Ok((None, Err(pending))),
            Begin::Send(sender, pending) => (sender, pending),
        };

        if let Err(error) = self.check_open() {
            self.handshake.reset();
            return Err(error);
        }

        let msg = Request {
            msg_id: self.gen_id(),
            entity_id: "".to_owned(),
            client_req: Some(ClientReq::GetFeaturesReq(GetFeaturesReq {})),
        };

        let handshake = self.handshake.clone();
        let on_response: OnceCallback = Box::new(move |resp: Response| {
            let result = match resp.client_resp {
                Some(ClientResp::GetFeaturesResp(features)) => Ok(Features(Arc::new(features))),
                Some(resp) => Err(resp.into()),
                None => Err(ClientError::ResponseAborted),
            };

            handshake.finish(result, sender);
            Ok(())
        });

        self.subscriptions_once
            .write()
            .await
            .insert(msg.msg_id, on_response);

        Ok((Some(msg), Err(pending)))
    }

    /// Forget the handshake `req` whose send failed, so the next request
    /// sends it again.
    async fn abandon_handshake(&self, req: &Request) {
        self.subscriptions_once.write().await.remove(&req.msg_id);
        self.handshake.reset();
    }

    /// The handshake to send ahead of `msg` when `msg` is this connection's
    /// first request.
    async fn precede_with_handshake(&self, msg: &Request) -> ClientResult<Option<Request>> {
        if matches!(msg.client_req, Some(ClientReq::GetFeaturesReq(_))) {
            return Ok(None);
        }

        Ok(self.begin_handshake().await?.0)
    }

    /// Send `msg` after `handshake`, polling both sends together so that no
    /// other request is sent between them.
    async fn send_after_handshake(
        &self,
        handshake: Option<Request>,
        msg: &Request,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let Some(handshake) = handshake else {
            tracing::debug!("SEND {}", msg);
            return (self.send)(msg).await;
        };

        tracing::debug!("SEND {}", handshake);
        tracing::debug!("SEND {}", msg);
        let (handshake_result, result) =
            futures::future::join((self.send)(&handshake), (self.send)(msg)).await;

        if handshake_result.is_err() {
            self.abandon_handshake(&handshake).await;
        }

        result
    }

    /// Whether this [`Client`] can currently reach its `Server`, and the error
    /// and reconnect function of the loss when it cannot.
    pub fn connection(&self) -> Connection {
        self.connection
            .read()
            .unwrap_or_else(|x| x.into_inner())
            .clone()
    }

    fn set_connection(&self, connection: Connection) -> Connection {
        let mut guard = self.connection.write().unwrap_or_else(|x| x.into_inner());

        std::mem::replace(&mut *guard, connection)
    }

    fn check_open(&self) -> ClientResult<()> {
        match self.connection() {
            Connection::Open => Ok(()),
            Connection::Lost { error, .. } => Err(ClientError::TransportError(error.to_string())),
        }
    }

    /// Handle a message from the external message queue.
    /// [`Client::handle_response`] is part of the low-level message-handling
    /// API necessary to implement new transports for a [`Client`]
    /// connection to a local-or-remote `perspective_server::Server`, and
    /// doesn't generally need to be called directly by "users" of a
    /// [`Client`] once connected.
    pub async fn handle_response<'a>(&'a self, msg: &'a [u8]) -> ClientResult<bool> {
        let msg = match Response::decode(msg) {
            Ok(msg) => msg,
            Err(error) => {
                let error = self.blame(error);
                if let Ok(ResponseEnvelope { msg_id }) = ResponseEnvelope::decode(msg) {
                    let handler = self.subscriptions_once.write().await.remove(&msg_id);
                    if let Some(handler) = handler {
                        handler(Response {
                            msg_id,
                            entity_id: String::new(),
                            client_resp: Some(ClientResp::ServerError(ServerError {
                                message: error.to_string(),
                                status_code: StatusCode::ServerError as i32,
                            })),
                        })?;
                    }
                }

                return Err(error);
            },
        };

        tracing::debug!("RECV {}", msg);
        let mut wr = self.subscriptions_once.write().await;
        if let Some(handler) = (*wr).remove(&msg.msg_id) {
            drop(wr);
            handler(msg)?;
            return Ok(true);
        }

        let handler = self.subscriptions.read().await.get(&msg.msg_id).cloned();
        drop(wr);
        if let Some(handler) = handler {
            handler(msg).await?;
            return Ok(true);
        }

        if let Response {
            client_resp: Some(ClientResp::ServerError(ServerError { message, .. })),
            ..
        } = &msg
        {
            tracing::error!("{}", message);
        } else {
            tracing::debug!("Received unsolicited server response: {}", msg);
        }

        Ok(false)
    }

    /// Handle an exception from the underlying transport, after which every
    /// request is rejected until `reconnect` succeeds.
    pub async fn handle_error<T, U>(
        &self,
        message: ClientError,
        reconnect: Option<T>,
    ) -> ClientResult<()>
    where
        T: Fn() -> U + Clone + Send + Sync + 'static,
        U: Future<Output = ClientResult<()>>,
    {
        let reconnect = reconnect.map(|f| {
            let connection = Arc::downgrade(&self.connection);
            let hosted = self.hosted.clone();
            let handshake = self.handshake.clone();
            ReconnectCallback(Arc::new(move || {
                clone!(f, connection, hosted, handshake);
                Box::pin(async move {
                    f().await?;
                    if let Some(connection) = connection.upgrade() {
                        hosted.set(None);
                        handshake.reset();
                        *connection.write().unwrap_or_else(|x| x.into_inner()) = Connection::Open;
                    }

                    Ok(())
                }) as LocalBoxFuture<'static, _>
            }))
        });

        let previous = self.set_connection(Connection::Lost {
            error: message.clone(),
            reconnect: reconnect.clone(),
        });

        if !previous.is_open() {
            return Ok(());
        }

        let subs = self.subscriptions_errors.read().await;
        let tasks = join_all(
            subs.values()
                .map(|callback| callback(message.clone(), reconnect.clone())),
        );

        tasks.await.into_iter().collect::<Result<(), _>>()?;
        drop(subs);
        self.close_and_error_subscriptions(&message).await
    }

    /// TODO Synthesize an error to provide to the caller, since the
    /// server did not respond and the other option is to just drop the call
    /// which results in a non-descript error message. It would be nice to
    /// have client-side failures be a native part of the Client API.
    async fn close_and_error_subscriptions(&self, message: &ClientError) -> ClientResult<()> {
        let synthetic_error = |msg_id| Response {
            msg_id,
            entity_id: "".to_string(),
            client_resp: Some(ClientResp::ServerError(ServerError {
                message: format!("{message}"),
                status_code: 2,
            })),
        };

        self.subscriptions.write().await.clear();
        let callbacks_once = self
            .subscriptions_once
            .write()
            .await
            .drain()
            .collect::<Vec<_>>();

        callbacks_once
            .into_iter()
            .try_for_each(|(msg_id, f)| f(synthetic_error(msg_id)))
    }

    pub async fn on_error<T, U, V>(&self, on_error: T) -> ClientResult<u32>
    where
        T: Fn(ClientError, Option<ReconnectCallback>) -> U + Clone + Send + Sync + 'static,
        U: Future<Output = V> + Send + 'static,
        V: Into<Result<(), ClientError>> + Sync + 'static,
    {
        let id = self.gen_id();
        let callback = asyncfn!(on_error, async move |x, y| on_error(x, y).await.into());
        self.subscriptions_errors
            .write()
            .await
            .insert(id, Box::new(move |x, y| Box::pin(callback(x, y))));

        Ok(id)
    }

    /// Generate a message ID unique to this client.
    pub(crate) fn gen_id(&self) -> u32 {
        self.id_gen.next()
    }

    pub(crate) async fn unsubscribe(&self, update_id: u32) -> ClientResult<()> {
        let callback = self
            .subscriptions
            .write()
            .await
            .remove(&update_id)
            .ok_or(ClientError::Unknown("remove_update".to_string()))?;

        drop(callback);
        Ok(())
    }

    /// Register a callback which is expected to respond exactly once.
    pub(crate) async fn subscribe_once(
        &self,
        msg: &Request,
        on_update: Box<dyn FnOnce(Response) -> ClientResult<()> + Send + Sync + 'static>,
    ) -> ClientResult<()> {
        self.check_open()?;
        let handshake = self.precede_with_handshake(msg).await?;
        self.subscriptions_once
            .write()
            .await
            .insert(msg.msg_id, on_update);

        if let Err(e) = self.send_after_handshake(handshake, msg).await {
            self.subscriptions_once.write().await.remove(&msg.msg_id);
            Err(ClientError::Unknown(e.to_string()))
        } else {
            Ok(())
        }
    }

    pub(crate) async fn subscribe<T, U>(&self, msg: &Request, on_update: T) -> ClientResult<()>
    where
        T: Fn(Response) -> U + Send + Sync + 'static,
        U: Future<Output = Result<(), ClientError>> + Send + 'static,
    {
        self.check_open()?;
        let handshake = self.precede_with_handshake(msg).await?;
        self.subscriptions
            .write()
            .await
            .insert(msg.msg_id, Arc::new(move |x| Box::pin(on_update(x))));

        if let Err(e) = self.send_after_handshake(handshake, msg).await {
            self.subscriptions.write().await.remove(&msg.msg_id);
            Err(ClientError::Unknown(e.to_string()))
        } else {
            Ok(())
        }
    }

    /// Send a `ClientReq` and await both the successful completion of the
    /// `send`, _and_ the `ClientResp` which is returned. The reply to a
    /// request whose future was dropped is discarded.
    pub(crate) async fn oneshot(&self, req: &Request) -> ClientResult<ClientResp> {
        let (sender, receiver) = futures::channel::oneshot::channel::<ClientResp>();
        let on_update = Box::new(move |res: Response| {
            let _ = sender.send(res.client_resp.unwrap());
            Ok(())
        });

        self.subscribe_once(req, on_update).await?;
        receiver
            .await
            .map_err(|_| ClientError::Unknown(format!("Internal error for req {req}")))
    }

    pub(crate) async fn get_features(&self) -> ClientResult<Features> {
        let (handshake, state) = self.begin_handshake().await?;
        if let Some(req) = handshake {
            tracing::debug!("SEND {}", req);
            if let Err(e) = (self.send)(&req).await {
                self.abandon_handshake(&req).await;
                return Err(ClientError::Unknown(e.to_string()));
            }
        }

        match state {
            Ok(result) => result,
            Err(pending) => pending.await.unwrap_or(Err(ClientError::ResponseAborted)),
        }
    }

    /// Creates a new [`Table`] from either a _schema_ or _data_.
    ///
    /// The [`Client::table`] factory function can be initialized with either a
    /// _schema_ (see [`Table::schema`]), or data in one of these formats:
    ///
    /// - Apache Arrow
    /// - CSV
    /// - JSON row-oriented
    /// - JSON column-oriented
    /// - NDJSON
    ///
    /// When instantiated with _data_, the schema is inferred from this data.
    /// While this is convenient, inferrence is sometimes imperfect e.g.
    /// when the input is empty, null or ambiguous. For these cases,
    /// [`Client::table`] can first be instantiated with a explicit schema.
    ///
    /// When instantiated with a _schema_, the resulting [`Table`] is empty but
    /// with known column names and column types. When subsqeuently
    /// populated with [`Table::update`], these columns will be _coerced_ to
    /// the schema's type. This behavior can be useful when
    /// [`Client::table`]'s column type inferences doesn't work.
    ///
    /// The resulting [`Table`] is _virtual_, and invoking its methods
    /// dispatches events to the `perspective_server::Server` this
    /// [`Client`] connects to, where the data is stored and all calculation
    /// occurs.
    ///
    /// When instantiated with a [`View`] of this [`Client`], the resulting
    /// [`Table`] is _derived_: it is read-only, its rows are the [`View`]'s
    /// output, and the engine keeps it current as the [`View`]'s source is
    /// updated.
    ///
    /// # Arguments
    ///
    /// - `arg` - Either _schema_, initialization _data_, or a [`View`].
    /// - `options` - Optional configuration which provides one of:
    ///     - `limit` - The max number of rows the resulting [`Table`] can
    ///       store.
    ///     - `index` - The column name to use as an _index_ column. If this
    ///       `Table` is being instantiated by _data_, this column name must be
    ///       present in the data.
    ///     - `name` - The name of the table. This will be generated if it is
    ///       not provided.
    ///     - `format` - The explicit format of the input data, can be one of
    ///       `"json"`, `"columns"`, `"csv"` or `"arrow"`. This overrides
    ///       language-specific type dispatch behavior, which allows stringified
    ///       and byte array alternative inputs.
    ///     - `schema` - The columns of a [`Table`] derived from a [`View`], in
    ///       place of the ones inferred from it.
    ///     - `metadata` - Markdown descriptions of the [`Table`] and its
    ///       columns; without it, a [`Table`] derived from a [`View`] (of any
    ///       [`Client`]) inherits the descriptions of its source's same-named
    ///       columns.
    ///
    /// # Examples
    ///
    /// Load a CSV from a `String`:
    ///
    /// ```no_run
    /// # use perspective_client::*;
    /// # async fn run(client: Client) -> Result<(), Box<dyn std::error::Error>> {
    /// let opts = TableInitOptions::default();
    /// let data = TableData::Update(UpdateData::Csv("x,y\n1,2\n3,4".into()));
    /// let table = client.table(data, opts).await?;
    /// # Ok(()) }
    /// ```
    pub async fn table(&self, input: TableData, options: TableInitOptions) -> ClientResult<Table> {
        let mut options = options;
        if let Some(index) = options.index.take() {
            options.index = Some(index.normalize()?);
        }

        options.metadata = options.metadata.take().and_then(normalize_metadata);
        if options.metadata.is_some() && !self.get_features().await?.metadata {
            return Err(ClientError::MetadataNotSupported);
        }

        let name = options.name.clone();
        if let TableData::View(view) = &input {
            let request_options: TableOptions = options.clone().into();
            let mut options = options;
            let source_index = view.source.as_ref().and_then(|x| x.options.index.clone());
            let config = view.get_config().await?;
            let is_pivoted = !config.group_by.is_empty();
            let keyed_by_group = options.index.is_none()
                && is_pivoted
                && config.split_by.is_empty()
                && config.group_rollup_mode == GroupRollupMode::Flat;
            if let (None, Some(index)) = (&options.index, &source_index) {
                let is_flat = config.group_by.is_empty() && config.split_by.is_empty();
                let has_index = index
                    .columns()
                    .iter()
                    .all(|column| config.columns.iter().flatten().any(|x| x == column));

                if is_flat && has_index {
                    options.index = Some(index.clone());
                }
            }

            if options.index.is_none() && options.limit.is_none() {
                options.limit = view.source.as_ref().and_then(|x| x.options.limit);
            }

            if view.client() == self {
                let data = TableData::View(view.clone());
                let table = self.crate_table_inner(data, request_options, name).await?;

                let has_keys = options
                    .schema
                    .as_ref()
                    .is_none_or(|schema| config.group_by.iter().all(|x| schema.contains_key(x)));

                if keyed_by_group && has_keys {
                    options.index = TableIndex::from_columns(config.group_by.clone());
                    options.limit = None;
                }

                return Ok(Table::new(
                    table.get_name().to_owned(),
                    self.clone(),
                    options.into(),
                ));
            }

            if options.schema.is_some() {
                return Err(ClientError::BadTableOptions);
            }

            if options.metadata.is_none()
                && config.split_by.is_empty()
                && let Some(source) = &view.source
            {
                options.metadata = self.inherited_metadata(view, &source.table).await?;
            }

            if keyed_by_group {
                options.index = TableIndex::from_columns(config.group_by.clone());
                options.limit = None;
            }

            let window = ViewWindow::default();
            let arrow = view.to_arrow(window).await?;
            let mut table = self
                .crate_table_inner(UpdateData::Arrow(arrow).into(), options.into(), name)
                .await?;

            let table_ = table.clone();
            let callback = asyncfn!(table_, update, async move |update: OnUpdateData| {
                let data = UpdateData::Arrow(update.delta.expect("Malformed message").into());
                if update.reset {
                    table_.replace(data).await.unwrap_or_log();
                } else {
                    let options = crate::UpdateOptions::default();
                    table_.update(data, options).await.unwrap_or_log();
                }
            });

            let options = OnUpdateOptions {
                mode: Some(OnUpdateMode::Row),
            };

            let update_token = view.on_update(callback, options).await?;
            let replica_index = table.get_index();
            let mirrors_removes =
                replica_index.is_some() && (is_pivoted || source_index == replica_index);

            let remove_token = if mirrors_removes {
                let table_ = table.clone();
                let callback = asyncfn!(table_, async move |removed: OnRemoveData| {
                    if let Some(indices) = removed.indices.as_ref().filter(|x| !x.is_empty()) {
                        let indices = UpdateData::Arrow(indices.clone().into());
                        table_.remove(indices).await.unwrap_or_log();
                    }
                });

                Some(view.on_remove(callback).await?)
            } else {
                None
            };

            table.view_binding = Some(ViewBinding {
                view: view.clone(),
                update_token,
                remove_token,
            });

            Ok(table)
        } else {
            self.crate_table_inner(input, options.into(), name).await
        }
    }

    /// The descriptions of `table`'s columns which `view`, a [`View`] of
    /// another [`Client`], also has, for this [`Client`]'s replica of `view`.
    async fn inherited_metadata(
        &self,
        view: &View,
        table: &str,
    ) -> ClientResult<Option<TableMetadata>> {
        let source = view.client();
        let snapshot = match source.hosted.get() {
            Some(snapshot) if snapshot.iter().any(|x| x.entity_id == table) => snapshot,
            _ => source.listing().await?,
        };

        let Some(metadata) = snapshot
            .iter()
            .find(|x| x.entity_id == table)
            .and_then(|x| x.metadata.as_ref())
            .filter(|x| !x.columns.is_empty())
        else {
            return Ok(None);
        };

        let schema = view.schema().await?;
        let columns = metadata
            .columns
            .iter()
            .filter(|(name, _)| schema.contains_key(name.as_str()))
            .map(|(name, column)| (name.clone(), column.clone()))
            .collect::<HashMap<_, _>>();

        if columns.is_empty() || !self.get_features().await?.metadata {
            return Ok(None);
        }

        Ok(Some(TableMetadata {
            description: None,
            columns,
        }))
    }

    async fn crate_table_inner(
        &self,
        input: TableData,
        options: TableOptions,
        name: Option<String>,
    ) -> ClientResult<Table> {
        let client_req = ClientReq::MakeTableReq(MakeTableReq {
            data: Some(input.into()),
            options: Some(options.clone().try_into()?),
        });

        let client = self.clone();
        match self.create_hosted(client_req, name).await? {
            (entity_id, ClientResp::MakeTableResp(_)) => Ok(Table::new(entity_id, client, options)),
            (_, resp) => Err(self.blame(resp)),
        }
    }

    /// The first `untitled-{n}` name this [`Client`] has not yet issued which
    /// the server does not host.
    async fn untitled_name(&self) -> ClientResult<String> {
        let taken = self.request_hosted_tables(false).await?;
        loop {
            let n = self
                .untitled
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

            let name = format!("untitled-{n}");
            if !taken.iter().any(|x| x.entity_id == name) {
                return Ok(name);
            }
        }
    }

    /// Send `client_req`, which creates a hosted [`Table`] named `name` (or
    /// an `untitled-{n}` name), renaming and resending a generated name which
    /// another [`Client`] took first.
    async fn create_hosted(
        &self,
        client_req: ClientReq,
        name: Option<String>,
    ) -> ClientResult<(String, ClientResp)> {
        const MAX_RENAMES: usize = 8;
        let generated = name.is_none();
        let mut msg = Request {
            msg_id: self.gen_id(),
            entity_id: match name {
                Some(name) => name,
                None => self.untitled_name().await?,
            },
            client_req: Some(client_req),
        };

        let mut renames = 0;
        loop {
            let resp = self.oneshot_changing_hosted(&msg).await?;
            let failed = matches!(resp, ClientResp::ServerError(_));
            if !generated || !failed || renames == MAX_RENAMES {
                return Ok((msg.entity_id, resp));
            }

            let taken = self.request_hosted_tables(false).await?;
            if !taken.iter().any(|x| x.entity_id == msg.entity_id) {
                return Ok((msg.entity_id, resp));
            }

            msg.entity_id = self.untitled_name().await?;
            msg.msg_id = self.gen_id();
            renames += 1;
        }
    }

    /// Create a new read-only [`Table`] by performing a JOIN on two source
    /// tables. The resulting table is reactive: when either source table is
    /// updated, the join is automatically recomputed.
    ///
    /// # Arguments
    ///
    /// * `left` - The left source table (as a [`Table`] or name string).
    /// * `right` - The right source table (as a [`Table`] or name string).
    /// * `on` - The column name to join on. Must exist in both tables with the
    ///   same type.
    /// * `options` - Join configuration (join type, table name).
    pub async fn join(
        &self,
        left: TableRef,
        right: TableRef,
        on: &str,
        options: JoinOptions,
    ) -> ClientResult<Table> {
        let join_type: JoinType = options.join_type.unwrap_or_default();
        let right_on_column = options.right_on.unwrap_or_default();
        let client_req = ClientReq::MakeJoinTableReq(MakeJoinTableReq {
            left_table_id: left.table_name().to_owned(),
            right_table_id: right.table_name().to_owned(),
            on_column: on.to_owned(),
            join_type: join_type.into(),
            right_on_column,
        });

        let client = self.clone();
        match self.create_hosted(client_req, options.name).await? {
            (entity_id, ClientResp::MakeJoinTableResp(_)) => {
                Ok(Table::new(entity_id, client, TableOptions {
                    index: Some(TableIndex::Column(on.to_owned())),
                    limit: None,
                    page_to_disk: None,
                    list_flatten: None,
                    struct_flatten: None,
                    map_flatten: None,
                    schema: None,
                    metadata: None,
                }))
            },
            (_, resp) => Err(self.blame(resp)),
        }
    }

    /// Send `msg`, which creates or deletes a hosted [`Table`], discarding
    /// the hosted-table snapshot before it is sent and after it is answered.
    pub(crate) async fn oneshot_changing_hosted(&self, msg: &Request) -> ClientResult<ClientResp> {
        self.hosted.set(None);
        let resp = self.oneshot(msg).await;
        self.hosted.set(None);
        resp
    }

    async fn request_hosted_tables(&self, metadata: bool) -> ClientResult<Vec<HostedTable>> {
        let msg = Request {
            msg_id: self.gen_id(),
            entity_id: "".to_owned(),
            client_req: Some(ClientReq::GetHostedTablesReq(GetHostedTablesReq {
                subscribe: false,
                metadata,
            })),
        };

        match self.oneshot(&msg).await? {
            ClientResp::GetHostedTablesResp(GetHostedTablesResp { table_infos }) => Ok(table_infos),
            resp => Err(self.blame(resp)),
        }
    }

    /// List the hosted [`Table`]s, requesting their metadata only when there
    /// is no snapshot or the listed names differ from the snapshot's.
    async fn listing(&self) -> ClientResult<Arc<Vec<HostedTable>>> {
        let _refresh = self.hosted.refresh.lock().await;
        if let Some(snapshot) = self.hosted.get() {
            let tables = self.request_hosted_tables(false).await?;
            if same_names(&tables, &snapshot) {
                return Ok(snapshot);
            }
        }

        let snapshot = Arc::new(self.request_hosted_tables(true).await?);
        self.hosted.set(Some(snapshot.clone()));
        Ok(snapshot)
    }

    /// The [`HostedTable`] named `name`, from the snapshot when it lists
    /// `name`.
    pub(crate) async fn hosted_table(&self, name: &str) -> ClientResult<HostedTable> {
        let snapshot = match self.hosted.get() {
            Some(snapshot) if snapshot.iter().any(|x| x.entity_id == name) => snapshot,
            _ => self.listing().await?,
        };

        snapshot
            .iter()
            .find(|x| x.entity_id == name)
            .cloned()
            .ok_or_else(|| ClientError::Unknown(format!("Unknown table \"{}\"", name)))
    }

    /// Opens a [`Table`] that is hosted on the `perspective_server::Server`
    /// that is connected to this [`Client`].
    ///
    /// The `name` property of [`TableInitOptions`] is used to identify each
    /// [`Table`]. [`Table`] `name`s can be looked up for each [`Client`]
    /// via [`Client::get_hosted_table_names`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use perspective_client::Client;
    /// # async fn run() -> Result<(), Box<dyn std::error::Error>> {
    /// # let client: Client = todo!();
    /// let table = client.open_table("table_one".to_owned()).await?;
    /// # Ok(()) }
    /// ```
    pub async fn open_table(&self, entity_id: String) -> ClientResult<Table> {
        let infos = self.listing().await?;

        // TODO fix this - name is repeated 2x
        if let Some(info) = infos.iter().find(|i| i.entity_id == entity_id) {
            let options = TableOptions {
                index: TableIndex::from_columns(info.index.clone()),
                limit: info.limit,
                page_to_disk: None,
                list_flatten: None,
                struct_flatten: None,
                map_flatten: None,
                schema: None,
                metadata: None,
            };

            let client = self.clone();
            Ok(Table::new(entity_id, client, options))
        } else {
            Err(ClientError::Unknown(format!(
                "Unknown table \"{}\"",
                entity_id
            )))
        }
    }

    /// Retrieves the names of all tables that this client has access to.
    ///
    /// `name` is a string identifier unique to the [`Table`] (per [`Client`]),
    /// which can be used in conjunction with [`Client::open_table`] to get
    /// a [`Table`] instance without the use of [`Client::table`]
    /// constructor directly (e.g., one created by another [`Client`]).
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use perspective_client::Client;
    /// # async fn run() -> Result<(), Box<dyn std::error::Error>> {
    /// # let client: Client = todo!();
    /// let tables = client.get_hosted_table_names().await?;
    /// # Ok(()) }
    /// ```
    pub async fn get_hosted_table_names(&self) -> ClientResult<Vec<String>> {
        Ok(self
            .listing()
            .await?
            .iter()
            .map(|i| i.entity_id.clone())
            .collect())
    }

    /// Retrieves the [`TableMetadata`] of each hosted [`Table`] which has any,
    /// by name.
    ///
    /// This is answered from this [`Client`]'s cache of the last listing when
    /// there is one (see [`Table::metadata`]), so it may omit a [`Table`]
    /// created since that listing.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use perspective_client::Client;
    /// # async fn run() -> Result<(), Box<dyn std::error::Error>> {
    /// # let client: Client = todo!();
    /// let metadata = client.get_hosted_table_metadata().await?;
    /// # Ok(()) }
    /// ```
    pub async fn get_hosted_table_metadata(&self) -> ClientResult<HashMap<String, TableMetadata>> {
        let snapshot = match self.hosted.get() {
            Some(snapshot) => snapshot,
            None => self.listing().await?,
        };

        Ok(snapshot
            .iter()
            .filter_map(|x| Some((x.entity_id.clone(), x.metadata.clone()?)))
            .collect())
    }

    /// Register a callback which is invoked whenever [`Client::table`] (on this
    /// [`Client`]) or [`Table::delete`] (on a [`Table`] belinging to this
    /// [`Client`]) are called.
    ///
    /// With `options.metadata`, each notification also refreshes this
    /// [`Client`]'s cache of hosted [`Table`] metadata, before `on_update` is
    /// called.
    pub async fn on_hosted_tables_update<T, U>(
        &self,
        on_update: T,
        options: HostedTablesUpdateOptions,
    ) -> ClientResult<u32>
    where
        T: Fn() -> U + Send + Sync + 'static,
        U: Future<Output = ()> + Send + 'static,
    {
        let on_update = Arc::new(on_update);
        let hosted = self.hosted.clone();
        let callback = asyncfn!(on_update, hosted, async move |resp: Response| {
            match resp.client_resp {
                Some(ClientResp::GetHostedTablesResp(GetHostedTablesResp { table_infos })) => {
                    if options.metadata {
                        hosted.set(Some(Arc::new(table_infos)));
                    }

                    on_update().await;
                    Ok(())
                },
                None => {
                    on_update().await;
                    Ok(())
                },
                resp => Err(resp.into()),
            }
        });

        let msg = Request {
            msg_id: self.gen_id(),
            entity_id: "".to_owned(),
            client_req: Some(ClientReq::GetHostedTablesReq(GetHostedTablesReq {
                subscribe: true,
                metadata: options.metadata,
            })),
        };

        self.subscribe(&msg, callback).await?;
        Ok(msg.msg_id)
    }

    /// Remove a callback previously registered via
    /// `Client::on_hosted_tables_update`.
    pub async fn remove_hosted_tables_update(&self, update_id: u32) -> ClientResult<()> {
        let msg = Request {
            msg_id: self.gen_id(),
            entity_id: "".to_owned(),
            client_req: Some(ClientReq::RemoveHostedTablesUpdateReq(
                RemoveHostedTablesUpdateReq { id: update_id },
            )),
        };

        self.unsubscribe(update_id).await?;
        match self.oneshot(&msg).await? {
            ClientResp::RemoveHostedTablesUpdateResp(_) => Ok(()),
            resp => Err(self.blame(resp)),
        }
    }

    /// Provides the [`SystemInfo`] struct, implementation-specific metadata
    /// about the [`perspective_server::Server`] runtime such as Memory and
    /// CPU usage.
    pub async fn system_info(&self) -> ClientResult<SystemInfo> {
        let msg = Request {
            msg_id: self.gen_id(),
            entity_id: "".to_string(),
            client_req: Some(ClientReq::ServerSystemInfoReq(ServerSystemInfoReq {})),
        };

        match self.oneshot(&msg).await? {
            ClientResp::ServerSystemInfoResp(resp) => {
                #[cfg(not(target_family = "wasm"))]
                let timestamp = Some(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)?
                        .as_millis() as u64,
                );

                #[cfg(target_family = "wasm")]
                let timestamp = None;

                let info = SystemInfo {
                    heap_size: resp.heap_size,
                    used_size: resp.used_size,
                    cpu_time: resp.cpu_time,
                    cpu_time_epoch: resp.cpu_time_epoch,
                    timestamp,
                    client_heap: None,
                    client_used: None,
                };

                Ok(info)
            },
            resp => Err(self.blame(resp)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures::executor::block_on;

    use super::*;

    fn counting_client() -> (Client, Arc<AtomicUsize>) {
        let sent = Arc::new(AtomicUsize::new(0));
        let client = Client::new_with_callback(ClientInitOptions::default(), {
            clone!(sent);
            move |_| {
                sent.fetch_add(1, Ordering::SeqCst);
                async { Ok(()) }
            }
        })
        .unwrap();

        (client, sent)
    }

    fn request(client: &Client) -> ClientResult<()> {
        let msg = Request {
            msg_id: client.gen_id(),
            entity_id: "".to_owned(),
            client_req: Some(ClientReq::GetFeaturesReq(GetFeaturesReq {})),
        };

        block_on(client.subscribe_once(&msg, Box::new(|_| Ok(()))))
    }

    #[test]
    fn test_lost_client_rejects_without_sending() {
        let (client, sent) = counting_client();
        let reconnect = || async { Ok::<(), ClientError>(()) };
        block_on(client.handle_error(ClientError::Unknown("closed".to_owned()), Some(reconnect)))
            .unwrap();

        assert!(!client.connection().is_open());
        assert!(block_on(client.get_hosted_table_names()).is_err());
        assert_eq!(sent.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn test_reconnect_reopens_client() {
        let (client, sent) = counting_client();
        let reconnect = || async { Ok::<(), ClientError>(()) };
        block_on(client.handle_error(ClientError::Unknown("closed".to_owned()), Some(reconnect)))
            .unwrap();

        let Connection::Lost {
            reconnect: Some(reconnect),
            ..
        } = client.connection()
        else {
            panic!("Expected a reconnectable lost connection");
        };

        block_on(reconnect()).unwrap();
        assert!(client.connection().is_open());
        request(&client).unwrap();
        assert_eq!(sent.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn test_on_error_fires_once_per_loss() {
        let (client, _) = counting_client();
        let fired = Arc::new(AtomicUsize::new(0));
        block_on(client.on_error({
            clone!(fired);
            move |_, _| {
                fired.fetch_add(1, Ordering::SeqCst);
                async { Ok::<(), ClientError>(()) }
            }
        }))
        .unwrap();

        let none = None::<fn() -> futures::future::Ready<ClientResult<()>>>;
        block_on(client.handle_error(ClientError::Unknown("a".to_owned()), none)).unwrap();
        block_on(client.handle_error(ClientError::Unknown("b".to_owned()), none)).unwrap();
        assert_eq!(fired.load(Ordering::SeqCst), 1);
        assert!(request(&client).is_err());
    }

    fn features_request(client: &Client) -> Request {
        Request {
            msg_id: client.gen_id(),
            entity_id: "".to_owned(),
            client_req: Some(ClientReq::GetFeaturesReq(GetFeaturesReq {})),
        }
    }

    fn features_reply(req: &Request) -> Vec<u8> {
        Response {
            msg_id: req.msg_id,
            entity_id: "".to_owned(),
            client_resp: Some(ClientResp::GetFeaturesResp(GetFeaturesResp::default())),
        }
        .encode_to_vec()
    }

    #[test]
    fn test_dropped_request_discards_reply() {
        let (client, sent) = counting_client();
        let dropped_req = features_request(&client);
        let kept_req = features_request(&client);
        block_on(async {
            let mut kept = Box::pin(client.oneshot(&kept_req));
            assert!(futures::poll!(&mut kept).is_pending());
            {
                let mut dropped = Box::pin(client.oneshot(&dropped_req));
                assert!(futures::poll!(&mut dropped).is_pending());
            }

            assert_eq!(sent.load(Ordering::SeqCst), 2);
            assert!(
                client
                    .handle_response(&features_reply(&dropped_req))
                    .await
                    .unwrap()
            );

            assert!(
                client
                    .handle_response(&features_reply(&kept_req))
                    .await
                    .unwrap()
            );

            assert!(matches!(kept.await, Ok(ClientResp::GetFeaturesResp(_))));
        });
    }

    #[test]
    fn test_dropped_request_discards_error_reply() {
        let (client, _) = counting_client();
        let dropped_req = features_request(&client);
        block_on(async {
            {
                let mut dropped = Box::pin(client.oneshot(&dropped_req));
                assert!(futures::poll!(&mut dropped).is_pending());
            }

            let reply = Response {
                msg_id: dropped_req.msg_id,
                entity_id: "".to_owned(),
                client_resp: Some(ClientResp::ServerError(ServerError {
                    message: "failed".to_owned(),
                    status_code: StatusCode::ServerError as i32,
                })),
            }
            .encode_to_vec();

            assert!(client.handle_response(&reply).await.unwrap());
        });
    }
}
