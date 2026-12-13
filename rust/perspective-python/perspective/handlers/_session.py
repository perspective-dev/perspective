#  ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
#  ┃ ██████ ██████ ██████       █      █      █      █      █ █▄  ▀███ █       ┃
#  ┃ ▄▄▄▄▄█ █▄▄▄▄▄ ▄▄▄▄▄█  ▀▀▀▀▀█▀▀▀▀▀ █ ▀▀▀▀▀█ ████████▌▐███ ███▄  ▀█ █ ▀▀▀▀▀ ┃
#  ┃ █▀▀▀▀▀ █▀▀▀▀▀ █▀██▀▀ ▄▄▄▄▄ █ ▄▄▄▄▄█ ▄▄▄▄▄█ ████████▌▐███ █████▄   █ ▄▄▄▄▄ ┃
#  ┃ █      ██████ █  ▀█▄       █ ██████      █      ███▌▐███ ███████▄ █       ┃
#  ┣━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┫
#  ┃ Copyright (c) 2017, the Perspective Authors.                              ┃
#  ┃ ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ ┃
#  ┃ This file is part of the Perspective library, distributed under the terms ┃
#  ┃ of the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). ┃
#  ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛

import asyncio
import threading

import perspective

DEFAULT_MAX_QUEUE_BYTES = 256 * 1024 * 1024


def open_session(server, executor=None, max_queue_bytes=None):
    """Open a session with `submit`, `recv` and `close` methods on `server`."""
    if isinstance(server, perspective.Server):
        return server.new_session(max_queue_bytes=max_queue_bytes)
    return CallbackSession(server, executor, max_queue_bytes)


async def pump(session, send):
    """Send every response batch from `session.recv()` until the session closes."""
    while (batch := await session.recv()) is not None:
        for msg in batch:
            await send(msg)


async def serve(session, read, send):
    """Run `read(session.submit)` and `pump(session, send)` until either ends."""
    reader = asyncio.ensure_future(read(session.submit))
    writer = asyncio.ensure_future(pump(session, send))
    try:
        done, _ = await asyncio.wait(
            (reader, writer), return_when=asyncio.FIRST_COMPLETED
        )
    finally:
        reader.cancel()
        writer.cancel()

    errors = [task.exception() for task in done if not task.cancelled()]
    for error in errors:
        if error is not None:
            raise error


class CallbackSession:
    """Adapt a callback-based `server.new_session(callback)` to `submit`, `recv` and `close`."""

    def __init__(self, server, executor, max_queue_bytes):
        self._loop = asyncio.get_running_loop()
        self._thread = threading.get_ident()
        self._executor = executor
        self._max_queue_bytes = (
            DEFAULT_MAX_QUEUE_BYTES if max_queue_bytes is None else max_queue_bytes
        )
        self._responses = []
        self._queued_bytes = 0
        self._error = None
        self._closed = False
        self._waiter = None
        self._requests = None
        self._session = server.new_session(self._respond)
        if executor is not None:
            self._requests = asyncio.Queue()
            self._worker = asyncio.ensure_future(self._drain())

    def submit(self, msg):
        if self._requests is None:
            self._session.handle_request(msg)
        else:
            self._requests.put_nowait(msg)

    async def recv(self):
        while not self._responses and self._error is None and not self._closed:
            self._waiter = self._loop.create_future()
            await self._waiter

        if self._error is not None:
            raise self._error

        if not self._responses:
            return None

        batch, self._responses, self._queued_bytes = self._responses, [], 0
        return batch

    def close(self):
        if self._closed:
            return

        self._closed = True
        self._wake()
        if self._requests is None:
            self._session.close()
        else:
            self._requests.put_nowait(None)

    def _respond(self, msg):
        if threading.get_ident() == self._thread:
            self._push(msg)
        else:
            self._loop.call_soon_threadsafe(self._push, msg)

    def _push(self, msg):
        if self._closed or self._error is not None:
            return

        self._queued_bytes += len(msg)
        if self._responses and self._queued_bytes > self._max_queue_bytes:
            self._fail(
                perspective.PerspectiveError(
                    f"Session exceeded `max_queue_bytes` ({self._max_queue_bytes} bytes)"
                )
            )
        else:
            self._responses.append(msg)
            self._wake()

    def _fail(self, error):
        if self._error is None:
            self._error = error
            self._wake()

    def _wake(self):
        if self._waiter is not None and not self._waiter.done():
            self._waiter.set_result(None)

    async def _drain(self):
        while (msg := await self._requests.get()) is not None:
            try:
                await self._loop.run_in_executor(
                    self._executor, self._session.handle_request, msg
                )
            except Exception as error:
                self._fail(error)

        await self._loop.run_in_executor(self._executor, self._session.close)
