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

import perspective

from perspective.handlers._session import open_session, serve


class PerspectiveStarletteHandler(object):
    """`PerspectiveStarletteHandler` is a drop-in implementation of Perspective.

    # Security

    `PerspectiveStarletteHandler` is a reference integration with no
    authentication, authorization, origin enforcement, or rate limiting,
    and is not safe to expose to untrusted networks — see
    [`SECURITY.md`](https://github.com/perspective-dev/perspective/blob/master/SECURITY.md)
    for the full threat model.

    # Arguments

    -   `perspective_server`: The server to host, defaulting to
        `perspective.GLOBAL_SERVER`.
    -   `websocket`: The Starlette `WebSocket` to serve.
    -   `executor`: An optional executor for processing requests on servers
        without a pull-based `new_session()`, such as virtual servers.
    -   `max_queue_bytes`: The unsent response bytes past which a connection
        is closed, defaulting to 256 MiB.

    # Examples

    >>> server = Server()
    >>> client = server.client()
    >>> client.table(pd.read_csv("superstore.csv"), name="data_source_one")
    >>> app = FastAPI()
    >>> async def endpoint(websocket: Websocket):
    ...     handler = PerspectiveStarletteHandler(server, websocket)
    ...     await handler.run()
    ... app.add_api_websocket_route('/websocket', endpoint)
    """

    def __init__(self, **kwargs):
        self._server = kwargs.pop("perspective_server", perspective.GLOBAL_SERVER)
        self._websocket = kwargs.pop("websocket")
        self._executor = kwargs.pop("executor", None)
        self._max_queue_bytes = kwargs.pop("max_queue_bytes", None)
        kwargs.pop("loop", None)
        super().__init__(**kwargs)

    async def run(self) -> None:
        self.session = open_session(self._server, self._executor, self._max_queue_bytes)
        try:
            await self._websocket.accept()
            await serve(self.session, self._read, self._websocket.send_bytes)
        finally:
            self.session.close()

    async def _read(self, submit):
        while True:
            submit(await self._websocket.receive_bytes())
