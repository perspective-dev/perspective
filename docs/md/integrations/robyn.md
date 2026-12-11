# Perspective with Robyn

<!-- description: Serve a real-time Perspective data grid, pivot table and charts from a Robyn application, using PerspectiveRobynHandler to host streaming tables over a WebSocket route. -->

`perspective-python` includes a WebSocket handler for
[Robyn](https://robyn.tech). Add one `@app.websocket` route and every `Table`
hosted by your `perspective.Server` is available to `<perspective-viewer>`
clients in the browser. Robyn 0.88 or later is required, since it is the first
release to deliver binary WebSocket frames to Python.

```bash
pip install "perspective-python[robyn]"
```

```python
from robyn import Robyn
from perspective import Server
from perspective.handlers.robyn import PerspectiveRobynHandler

server = Server()
client = server.new_local_client()
table = client.table(
    {"symbol": "string", "price": "float", "time": "datetime"},
    index="symbol",
    name="prices",
)

app = Robyn(__file__)

@app.websocket("/websocket")
async def websocket(websocket):
    handler = PerspectiveRobynHandler(
        perspective_server=server,
        websocket=websocket,
    )

    await handler.run()

if __name__ == "__main__":
    app.start(host="0.0.0.0", port=8080)
```

Anything in your application can now write to the table, such as a route:

```python
@app.post("/ticks")
def ticks(request):
    table.update(request.json())
    return {"ok": True}
```

In the browser:

```javascript
const websocket = await perspective.websocket("ws://localhost:8080/websocket");
const table = await websocket.open_table("prices");
await document.querySelector("perspective-viewer").load(table);
```

## Message size

Robyn rejects incoming WebSocket frames larger than `ROBYN_MAX_PAYLOAD_SIZE`
bytes, which defaults to 1 MB. Requests from `<perspective-viewer>` are small,
but a browser client which creates or updates a table with a large dataset
needs a higher limit, set in the environment or in `robyn.env`:

```bash
ROBYN_MAX_PAYLOAD_SIZE=268435456 python server.py
```

## Processes

Each process started by Robyn's `--processes` flag runs its own copy of your
module, so each has its own `perspective.Server` and tables. Run a single
process (the default), or feed every process the same data.

- [Hosting a WebSocket server](../how_to/python/websocket.md) — replicated vs
  server-only modes.
- [Multithreading](../how_to/python/multithreading.md) — how handlers use
  threads, and `on_poll_request`.
- [`python-robyn` example](https://github.com/perspective-dev/perspective/tree/master/examples/python-robyn)
