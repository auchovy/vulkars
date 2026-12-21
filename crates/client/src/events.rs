// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务端事件流：把 SSE 字节流解码为 [`Event`] 或会话日志条目。

use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};

use futures_util::{Stream, StreamExt, stream};
use protocol::event::Event;
use protocol::session::SessionLogEntry;
use serde::de::DeserializeOwned;

use crate::error::ClientError;
use crate::transport::SseParser;

/// `GET /api/event` 的事件流，每次产出一个已反序列化的事件。
pub struct EventStream {
    inner: Pin<Box<dyn Stream<Item = Result<Event, ClientError>> + Send>>,
}

/// `GET /api/experimental/session/:session_id/log?follow=true` 的日志流。
pub struct LogStream {
    inner: Pin<Box<dyn Stream<Item = Result<SessionLogEntry, ClientError>> + Send>>,
}

struct StreamState<S, T> {
    source: Pin<Box<S>>,
    parser: SseParser,
    queue: VecDeque<Result<T, ClientError>>,
}

impl EventStream {
    /// 包装上游字节流；传输错误与帧解析错误均以 `Err` 产出。
    pub(crate) fn new<S, B>(source: S) -> Self
    where
        S: Stream<Item = Result<B, reqwest::Error>> + Send + 'static,
        B: AsRef<[u8]> + Send + 'static,
    {
        Self {
            inner: decode_stream(source, "event"),
        }
    }
}

impl LogStream {
    /// 包装日志回放/跟随字节流；错误语义与 [`EventStream`] 一致。
    pub(crate) fn new<S, B>(source: S) -> Self
    where
        S: Stream<Item = Result<B, reqwest::Error>> + Send + 'static,
        B: AsRef<[u8]> + Send + 'static,
    {
        Self {
            inner: decode_stream(source, "session log"),
        }
    }
}

fn decode_stream<S, B, T>(
    source: S,
    label: &'static str,
) -> Pin<Box<dyn Stream<Item = Result<T, ClientError>> + Send>>
where
    S: Stream<Item = Result<B, reqwest::Error>> + Send + 'static,
    B: AsRef<[u8]> + Send + 'static,
    T: DeserializeOwned + Send + 'static,
{
    let state = StreamState {
        source: Box::pin(source),
        parser: SseParser::default(),
        queue: VecDeque::new(),
    };
    let stream = stream::unfold(state, move |mut state| async move {
        loop {
            if let Some(item) = state.queue.pop_front() {
                return Some((item, state));
            }
            match state.source.next().await {
                Some(Ok(chunk)) => {
                    let frames = state.parser.push(chunk.as_ref());
                    let decoded = frames
                        .into_iter()
                        .map(|frame| decode_frame(frame, label));
                    state.queue.extend(decoded);
                }
                Some(Err(error)) => {
                    let error = ClientError::Transport(error.to_string());
                    return Some((Err(error), state));
                }
                None => return None,
            }
        }
    });
    Box::pin(stream)
}

fn decode_frame<T: DeserializeOwned>(
    frame: Result<String, ClientError>,
    label: &'static str,
) -> Result<T, ClientError> {
    let payload = frame?;
    serde_json::from_str(&payload).map_err(|error| {
        ClientError::Decode(format!("invalid {label} JSON: {error}"))
    })
}

impl Stream for EventStream {
    type Item = Result<Event, ClientError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.get_mut().inner.as_mut().poll_next(cx)
    }
}

impl Stream for LogStream {
    type Item = Result<SessionLogEntry, ClientError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.get_mut().inner.as_mut().poll_next(cx)
    }
}
