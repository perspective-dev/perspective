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

import logging
import os.path

from robyn import Robyn, serve_html

from perspective import Server
from perspective.handlers.robyn import PerspectiveRobynHandler


here = os.path.abspath(os.path.dirname(__file__))
tornado_example = os.path.join(here, "..", "python-tornado")
file_path = os.path.join(
    tornado_example, "node_modules", "superstore-arrow", "superstore.lz4.arrow"
)


def make_app():
    server = Server()
    client = server.new_local_client()
    with open(file_path, mode="rb") as file:
        client.table(file.read(), index="Row ID", name="data_source_one")

    app = Robyn(__file__)

    @app.websocket("/websocket")
    async def websocket(websocket):
        handler = PerspectiveRobynHandler(
            perspective_server=server, websocket=websocket
        )

        await handler.run()

    @app.get("/")
    def index(request):
        return serve_html(os.path.join(tornado_example, "index.html"))

    app.serve_directory(
        route="/node_modules",
        directory_path=os.path.join(here, "..", "..", "node_modules"),
    )

    return app


if __name__ == "__main__":
    app = make_app()
    logging.critical("Listening on http://localhost:8080")
    app.start(host="0.0.0.0", port=8080)
