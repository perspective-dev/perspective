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

import pyarrow as pa
import pytest

from perspective import AsyncClient, Client, Server


def run_threads(*targets):
    errors = []

    def guarded(target):
        try:
            target()
        except Exception as e:
            errors.append(e)

    threads = [threading.Thread(target=guarded, args=(x,)) for x in targets]
    for thread in threads:
        thread.start()

    for thread in threads:
        thread.join()

    assert errors == []


def open_client(server, name="shared"):
    return server.new_local_client().open_table(name)


class TestConcurrentSessions:
    def test_update_is_applied_while_another_session_updates(self):
        server = Server()
        done = threading.Event()
        stale = []

        def neighbor():
            table = server.new_local_client().table({"x": "integer"}, index="x")
            while not done.is_set():
                table.update([{"x": 1}])

        def writer():
            table = server.new_local_client().table(
                {"id": "integer", "v": "integer"}, index="id"
            )
            view = table.view()
            try:
                for value in range(5000):
                    table.update([{"id": 1, "v": value}])
                    if view.to_columns()["v"] != [value]:
                        stale.append(value)
            finally:
                done.set()

        run_threads(neighbor, neighbor, writer)
        assert stale == []

    def test_make_port_from_many_sessions(self):
        server = Server()
        server.new_local_client().table([{"id": 1}], name="shared", index="id")
        ports = []

        def session():
            table = open_client(server)
            ports.extend([table.make_port() for _ in range(200)])

        run_threads(*[session] * 4)
        assert sorted(ports) == list(range(1, 801))

    def test_create_and_delete_views_from_many_sessions(self):
        server = Server()
        server.new_local_client().table([{"id": 1}], name="shared", index="id")

        def session():
            table = open_client(server)
            for _ in range(2000):
                table.view().delete()

        run_threads(*[session] * 4)

    def test_concurrent_appends_keep_every_row(self):
        server = Server()
        server.new_local_client().table({"x": "integer"}, name="shared")
        rows = [{"x": i} for i in range(50)]

        def session():
            table = open_client(server)
            for _ in range(1000):
                table.update(rows)

        run_threads(*[session] * 4)
        assert open_client(server).size() == 200000

    def test_only_one_session_creates_a_table_name(self):
        server = Server()
        barrier = threading.Barrier(4)
        created = []

        def session():
            client = server.new_local_client()
            for i in range(20):
                barrier.wait()
                try:
                    client.table({"x": list(range(20000))}, name=f"t{i}")
                    created.append(i)
                except Exception as e:
                    assert "already exists" in str(e)

        run_threads(*[session] * 4)
        assert sorted(created) == list(range(20))

    def test_join_is_current_after_another_session_reads_its_source(self):
        server = Server()
        owner = server.new_local_client()
        left = owner.table([{"id": 1, "a": 1}], index="id", name="left")
        right = owner.table([{"id": 1, "b": 1}], index="id")
        joined = owner.join(left, right, "id").view()
        left_view = left.view()
        reads = []

        def respond(msg):
            client.handle_response(msg)
            reads.append(left_view.num_rows())

        session = server.new_session(respond)
        client = Client(session.handle_request, session.close)
        client.open_table("left").update([{"id": 1, "a": 2}])
        assert len(reads) > 0
        assert joined.to_records() == [{"id": 1, "a": 2, "b": 1}]

    def test_overlapping_joins_converge_under_concurrent_updates(self):
        server = Server()
        owner = server.new_local_client()
        a = owner.table({"id": "integer", "a": "integer"}, index="id", name="a")
        b = owner.table({"id": "integer", "b": "integer"}, index="id", name="b")
        ab = owner.join(a, b, "id").view()
        ba = owner.join(b, a, "id").view()

        def writer(name):
            def run():
                table = open_client(server, name)
                for i in range(500):
                    table.update([{"id": i % 20, name: i}])

            return run

        def reader():
            for _ in range(500):
                ab.to_columns()
                ba.to_columns()

        run_threads(writer("a"), writer("b"), reader)
        expected = [{"id": i, "a": 480 + i, "b": 480 + i} for i in range(20)]
        assert ab.to_records() == expected
        assert ba.to_records() == expected

    @pytest.mark.asyncio
    async def test_pull_session_receives_deltas_in_order(self):
        server = Server()
        server.new_local_client().table({"x": "integer"}, name="shared")
        session = server.new_session()

        async def send_request(msg):
            session.submit(msg)

        client = AsyncClient(send_request)

        async def pump():
            while (batch := await session.recv()) is not None:
                for msg in batch:
                    await client.handle_response(msg)

        pumping = asyncio.ensure_future(pump())
        table = await client.open_table("shared")
        view = await table.view(
            columns=["x"], aggregates={"x": "count"}, group_rollup_mode="total"
        )

        counts = []

        def on_update(port_id, delta):
            counts.append(pa.ipc.open_stream(delta).read_all()["x"][0].as_py())

        await view.on_update(on_update, mode="row")
        assert await table.size() == 0

        def writer():
            shared = open_client(server)
            for _ in range(500):
                shared.update([{"x": 1}])

        await asyncio.to_thread(run_threads, writer, writer)
        assert await table.size() == 1000
        session.close()
        await asyncio.wait_for(pumping, 5)
        assert counts == sorted(counts)
        assert counts[-1] == 1000
