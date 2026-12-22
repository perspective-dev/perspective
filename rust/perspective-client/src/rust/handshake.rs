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

use std::sync::{Arc, Mutex};

use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::Shared;
use serde::{Deserialize, Serialize};

use crate::client::Features;
use crate::proto::{GetFeaturesResp, ServerMetadata};
use crate::utils::ClientError;
use crate::version::Version;

/// This crate's release, which every handshake compares the server's with.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Options for [`crate::Client::new`] and [`crate::Client::new_with_callback`].
#[derive(Clone, Debug, Default, Deserialize, Serialize, schemars::JsonSchema)]
pub struct ClientInitOptions {
    /// The `Client`'s name, generated when omitted. A Python process and a
    /// `<perspective-viewer>` each require the names they hold to be unique.
    #[serde(default)]
    pub name: Option<String>,

    /// What this `Client` connects to, fixed for its life.
    #[serde(default)]
    pub metadata: Option<ClientMetadata>,
}

/// The metadata of a `Client`, whose `description` is markdown.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
pub struct ClientMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl ClientMetadata {
    /// This metadata without an empty description.
    pub(crate) fn normalize(self) -> Self {
        ClientMetadata {
            description: self.description.filter(|x| !x.is_empty()),
        }
    }
}

/// Options for constructing a server, whose identity every handshake reports.
#[derive(Clone, Debug, Default, Deserialize, Serialize, schemars::JsonSchema)]
pub struct ServerInitOptions {
    /// The server's display name.
    #[serde(default)]
    pub name: Option<String>,

    /// What this server hosts, fixed for its life.
    #[serde(default)]
    pub metadata: Option<ServerMetadata>,
}

impl ServerInitOptions {
    /// The handshake fields of a `GetFeaturesResp` for this server, stamped
    /// with this crate's release.
    pub fn features_template(&self) -> GetFeaturesResp {
        GetFeaturesResp {
            version: VERSION.to_owned(),
            server_name: self.name.clone().filter(|x| !x.is_empty()),
            server_metadata: self
                .metadata
                .clone()
                .map(|x| ServerMetadata {
                    description: x.description.filter(|x| !x.is_empty()),
                })
                .filter(|x| x.description.is_some()),
            ..GetFeaturesResp::default()
        }
    }
}

type HandshakeResult = Result<Features, ClientError>;

pub(crate) type PendingHandshake = Shared<oneshot::Receiver<HandshakeResult>>;

#[derive(Clone, Default)]
enum State {
    #[default]
    NotSent,
    Pending(PendingHandshake),
    Done(HandshakeResult),
}

/// The state of a `Client`'s handshake with its current connection.
#[derive(Clone, Default)]
pub(crate) struct Handshake(Arc<Mutex<State>>);

/// What a caller of [`Handshake::begin`] must do next.
pub(crate) enum Begin {
    /// The handshake is in flight or answered; wait on this if needed.
    Started(PendingHandshake),

    /// The handshake has an answer.
    Done(HandshakeResult),

    /// This caller must send the handshake, resolving `sender` when it is
    /// answered.
    Send(oneshot::Sender<HandshakeResult>, PendingHandshake),
}

impl Handshake {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|x| x.into_inner())
    }

    /// Claim the handshake if it has not been sent.
    pub(crate) fn begin(&self) -> Begin {
        let mut state = self.state();
        match &*state {
            State::Done(result) => Begin::Done(result.clone()),
            State::Pending(pending) => Begin::Started(pending.clone()),
            State::NotSent => {
                let (sender, receiver) = oneshot::channel();
                let pending = receiver.shared();
                *state = State::Pending(pending.clone());
                Begin::Send(sender, pending)
            },
        }
    }

    /// Record the server's answer, warning once on a release mismatch.
    pub(crate) fn finish(&self, result: HandshakeResult, sender: oneshot::Sender<HandshakeResult>) {
        if let Ok(features) = &result
            && let Some(server) = mismatched(&features.version)
        {
            tracing::warn!(
                "Perspective client {VERSION} is connected to server {server}; their major.minor \
                 releases differ, which may cause errors"
            );
        }

        *self.state() = State::Done(result.clone());
        let _ = sender.send(result);
    }

    /// Forget a handshake which could not be sent, or a connection which was
    /// replaced.
    pub(crate) fn reset(&self) {
        *self.state() = State::NotSent;
    }

    /// The server's release when the answered handshake shows it differs
    /// from this client's `major.minor`.
    pub(crate) fn mismatch(&self) -> Option<String> {
        match &*self.state() {
            State::Done(Ok(features)) => mismatched(&features.version),
            _ => None,
        }
    }
}

/// `server` (or a placeholder when empty) when it is not this crate's
/// `major.minor`.
fn mismatched(server: &str) -> Option<String> {
    let client = Version::parse(VERSION)?;
    match Version::parse(server) {
        Some(version) if version.same_minor(&client) => None,
        Some(_) => Some(server.to_owned()),
        None => Some("of an unknown release".to_owned()),
    }
}
