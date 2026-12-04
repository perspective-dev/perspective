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

import pytest

import perspective as psp

server = psp.Server()
client = server.new_local_client()
Table = client.table

SALES = {"description": "**Gross** sales in USD"}
METADATA = {"description": "One row per order", "columns": {"sales": SALES}}
DATA = {"region": ["east", "west"], "sales": [1.5, 2.5]}


class TestTableMetadata(object):
    def test_round_trip(self):
        tbl = Table(DATA, metadata=METADATA)
        assert tbl.metadata() == METADATA
        assert Table(DATA).metadata() == {}

    def test_unknown_column_rejects(self):
        with pytest.raises(Exception, match='has no column "missing"'):
            Table(DATA, metadata={"columns": {"missing": SALES}})

    def test_metadata_subscription(self):
        other = server.new_local_client()
        other.get_hosted_table_names()
        updates = []
        other.on_hosted_tables_update(lambda: updates.append(True), metadata=True)
        tbl = Table(DATA, metadata=METADATA)
        assert len(updates) > 0
        assert other.get_hosted_table_metadata()[tbl.get_name()] == METADATA

    def test_replica_inherits_column_descriptions(self):
        source = Table(DATA, metadata=METADATA)
        view = source.view(columns=["sales"])
        replica_client = psp.Server().new_local_client()
        replica = replica_client.table(view)
        assert replica.metadata() == {"columns": {"sales": SALES}}
