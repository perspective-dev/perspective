# Multi-threading

Perspective's API is thread-safe, so methods may be called from different threads without additional consideration for safety/exclusivity/correctness. All `perspective.Client` and `perspective.Server` API methods release the GIL, which can be exploited for parallelism.

Each `Table` in a `perspective.Server` has its own reader/writer lock, shared with any `Table` made from one of its `View`s:

- Reads, such as `View.to_arrow` and `Table.size`, run in parallel with each other, and with any work on other `Table`s.
- `Table.update`, `Table.remove` and `Table.replace` decode their input while reads continue, then block that `Table`'s reads while the change is applied to it and its `View`s. A `Table` applies one update at a time.
- `Table.view`, `View.delete` and other calls which change a `Table`'s `View`s also block its reads while they run.
- A join `Table` is recomputed after each update to one of its sources, which blocks updates to both sources but not reads of them.

Once `Table.update` returns, the update is visible to every reader of that `Table`, unless the `Server` was given [`on_poll_request`](#on_poll_request). It is also visible through join `Table`s when `Table.update` was called on an in-process `Client`; over a WebSocket, a join may update just after the call returns.

### Callback order

`View.on_update` callbacks run on whichever thread made the update. When several threads update the same `Table`, two callbacks for the same `View` may run at the same time or out of order. Clients connected through one of the [server handlers](#server-handlers) receive their messages in order.

Interally, `perspective.Server` also dispatches to a thread pool for some
operations, enabling better parallelism and overall better query performance.
This independent threadpool size can be controlled via
`perspective.set_num_cpus()`, or the `OMP_NUM_THREADS` environment variable.

```python
import perspective

perspective.set_num_cpus(2)
```

## Server handlers

Perspective's server handlers process each connection's requests to a
`perspective.Server` in order on Perspective's own thread pool, so a query
never blocks the web server's event loop, and responses are queued without the
GIL. Because requests run on that pool, `View.on_update` callbacks triggered
by a WebSocket client's request also run there, not on the event loop thread.

A connection whose unsent responses exceed `max_queue_bytes` (256 MiB by
default) is closed:

```python
from tornado.web import Application
from perspective.handlers.tornado import PerspectiveTornadoHandler
from perspective import Server

args = {"perspective_server": Server(), "max_queue_bytes": 64 * 1024 * 1024}

app = Application(
    [
        (r"/websocket", PerspectiveTornadoHandler, args),

        # ...

    ]
)
```

Virtual servers run their queries in Python, so they process requests on the
event loop unless the handler is given an `executor`, which runs them on a
thread pool, still in order per connection:

```python
from concurrent.futures import ThreadPoolExecutor
from perspective.virtual_servers.duckdb import DuckDBVirtualServer

args = {
    "perspective_server": DuckDBVirtualServer(db),
    "executor": ThreadPoolExecutor(),
}
```

## `on_poll_request`

`on_poll_request` is an optional keyword argument for `Server()`, which which
can be applied in cases where overlapping `Table.update` calls can be safely
deferred.

When providing a callback function to `on_poll_request`, the `Server` will
invoke your callback when there are updates that need to be flushed, after which
you must _eventually_ call `Server.poll` (or else no updates will be processed).

The exact implementation of `on_poll_request` will depend on the context. A
simple example which batches calls via `threading.Lock`:

```python
lock = threading.Lock()

def on_poll_request(perspective_server):
    if lock.acquire(blocking=False):
        try:
            perspective_server.poll()
        finally:
            lock.release()

server = Server(on_poll_request=on_poll_request)
```
