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
import contextlib
import os
import socket
import subprocess
import sys
import threading
import time

import pytest
import websocket
from robyn import WebSocketDisconnect

import perspective
from perspective import AsyncClient, Client, Server
from perspective.handlers.robyn import PerspectiveRobynHandler

APP = """
import os

from robyn import Robyn

from perspective import Server
from perspective.handlers.robyn import PerspectiveRobynHandler

server = Server()
server.new_local_client().table({"k": [1, 2, 3]}, name="t")
app = Robyn(__file__)


@app.websocket("/websocket")
async def handler(websocket):
    await PerspectiveRobynHandler(perspective_server=server, websocket=websocket).run()


app.start(host="127.0.0.1", port=int(os.environ["PERSPECTIVE_TEST_PORT"]))
"""


class LoopbackWebSocket:
    def __init__(self):
        self.inbox = asyncio.Queue()
        self.client = None

    async def receive_bytes(self):
        msg = await self.inbox.get()
        if msg is None:
            raise WebSocketDisconnect()
        return msg

    async def send_bytes(self, msg):
        await self.client.handle_response(msg)


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def wait_for_port(port, process):
    for _ in range(300):
        if process.poll() is not None:
            raise RuntimeError(f"Robyn exited with {process.returncode}")
        with socket.socket() as sock:
            if sock.connect_ex(("127.0.0.1", port)) == 0:
                return
        time.sleep(0.1)
    raise TimeoutError(f"Robyn did not listen on {port}")


class TestRobynHandler:
    @pytest.mark.asyncio
    async def test_serves_requests_and_updates(self):
        server = Server()
        server_table = server.new_local_client().table(
            {"k": "integer", "v": "integer"}, index="k", name="t"
        )

        ws = LoopbackWebSocket()

        async def send_request(msg):
            ws.inbox.put_nowait(msg)

        handler = PerspectiveRobynHandler(perspective_server=server, websocket=ws)
        task = asyncio.ensure_future(handler.run())
        ws.client = AsyncClient(send_request)
        table = await ws.client.open_table("t")
        view = await table.view()
        updates = []
        await view.on_update(lambda *args: updates.append(args))
        assert await table.size() == 0
        server_table.update([{"k": 1, "v": 1}])
        assert await table.size() == 1
        assert len(updates) == 1

        ws.inbox.put_nowait(None)
        with pytest.raises(WebSocketDisconnect):
            await asyncio.wait_for(task, 5)

    def test_serves_a_robyn_app(self, tmp_path):
        script = tmp_path / "app.py"
        script.write_text(APP)
        port = free_port()
        root = os.path.dirname(os.path.dirname(perspective.__file__))
        env = {
            **os.environ,
            "PERSPECTIVE_TEST_PORT": str(port),
            "PYTHONPATH": os.pathsep.join(
                [root, *filter(None, [os.environ.get("PYTHONPATH")])]
            ),
        }

        process = subprocess.Popen(
            [sys.executable, str(script)],
            cwd=tmp_path,
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

        try:
            wait_for_port(port, process)
            connection = websocket.create_connection(f"ws://127.0.0.1:{port}/websocket")

            client = Client(connection.send_binary)

            def read():
                with contextlib.suppress(Exception):
                    while True:
                        client.handle_response(connection.recv())

            reader = threading.Thread(target=read)
            reader.start()
            try:
                assert client.open_table("t").size() == 3
            finally:
                connection.close()
                reader.join()
        finally:
            process.terminate()
            try:
                process.wait(10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
