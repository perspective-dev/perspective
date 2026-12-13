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
import random
import time
from concurrent.futures import ThreadPoolExecutor

import pytest

from perspective import AsyncClient, Client, PerspectiveError, Server
from perspective.handlers._session import open_session

SCHEMA = {"k": "integer", "v": "integer"}


def make_server():
    server = Server()
    table = server.new_local_client().table(SCHEMA, index="k", name="t")
    return server, table


def recorded_requests(count):
    server, _ = make_server()
    requests = []

    def handle_request(msg):
        requests.append(msg)
        session.handle_request(msg)

    session = server.new_session(lambda msg: client.handle_response(msg))
    client = Client(handle_request)
    table = client.open_table("t")
    for i in range(count):
        table.update([{"k": 0, "v": i}])

    session.close()
    return requests


async def wait_for_value(table, expected):
    view = table.view()
    for _ in range(500):
        if view.to_columns()["v"] == [expected]:
            return
        await asyncio.sleep(0.01)
    raise TimeoutError(view.to_columns())


class EchoSession:
    def __init__(self, callback):
        self.callback = callback

    def handle_request(self, msg):
        time.sleep(random.random() / 100)
        self.callback(msg)

    def close(self):
        pass


class EchoServer:
    def new_session(self, callback):
        return EchoSession(callback)


class TestPullSession:
    @pytest.mark.asyncio
    async def test_submitted_requests_are_processed_in_order(self):
        requests = recorded_requests(100)
        server, table = make_server()
        session = server.new_session()
        for msg in requests:
            session.submit(msg)

        session.close()
        while await asyncio.wait_for(session.recv(), 5) is not None:
            pass

        assert table.view().to_columns() == {"k": [0], "v": [99]}

    @pytest.mark.asyncio
    async def test_exceeding_max_queue_bytes_fails_recv(self):
        requests = recorded_requests(10)
        server, table = make_server()
        session = server.new_session(max_queue_bytes=1)
        for msg in requests:
            session.submit(msg)

        await wait_for_value(table, 9)
        with pytest.raises(PerspectiveError, match="max_queue_bytes"):
            await asyncio.wait_for(session.recv(), 5)

        session.close()

    def test_max_queue_bytes_requires_pull_session(self):
        with pytest.raises(ValueError):
            Server().new_session(lambda msg: None, max_queue_bytes=1)

    @pytest.mark.asyncio
    async def test_callback_session_executor_preserves_order(self):
        executor = ThreadPoolExecutor(4)
        session = open_session(EchoServer(), executor)
        expected = [str(i).encode() for i in range(20)]
        for msg in expected:
            session.submit(msg)

        received = []
        while len(received) < len(expected):
            received.extend(await asyncio.wait_for(session.recv(), 5))

        session.close()
        await asyncio.wait_for(session._worker, 5)
        executor.shutdown()
        assert received == expected


class TestStarletteHandler:
    @pytest.mark.asyncio
    async def test_serves_requests_and_updates(self):
        websockets = pytest.importorskip("starlette.websockets")
        from perspective.handlers.starlette import PerspectiveStarletteHandler

        class LoopbackWebSocket:
            def __init__(self):
                self.inbox = asyncio.Queue()

            async def accept(self):
                pass

            async def receive_bytes(self):
                msg = await self.inbox.get()
                if msg is None:
                    raise websockets.WebSocketDisconnect(1000)
                return msg

            async def send_bytes(self, msg):
                await client.handle_response(msg)

        async def send_request(msg):
            websocket.inbox.put_nowait(msg)

        server, server_table = make_server()
        websocket = LoopbackWebSocket()
        handler = PerspectiveStarletteHandler(
            perspective_server=server, websocket=websocket
        )

        task = asyncio.ensure_future(handler.run())
        client = AsyncClient(send_request)
        table = await client.open_table("t")
        view = await table.view()
        updates = []
        await view.on_update(lambda *args: updates.append(args))
        assert await table.size() == 0
        server_table.update([{"k": 1, "v": 1}])
        assert await table.size() == 1
        assert len(updates) == 1

        websocket.inbox.put_nowait(None)
        with pytest.raises(websockets.WebSocketDisconnect):
            await asyncio.wait_for(task, 5)
