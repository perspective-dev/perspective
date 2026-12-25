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

import ast
import pathlib
import typing

import perspective
import perspective.types as types

FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef)


class TestTypes:
    def test_every_typeddict_resolves(self):
        typeddicts = [
            value
            for value in vars(types).values()
            if isinstance(value, type) and typing.is_typeddict(value)
        ]

        assert typeddicts
        for typeddict in typeddicts:
            typing.get_type_hints(typeddict, include_extras=True)

    def test_every_root_is_defined(self):
        for name in types.__all__:
            assert hasattr(types, name)

    def test_update_keys_are_optional_and_nullable(self):
        hints = typing.get_type_hints(types.ViewerConfigUpdate, include_extras=True)
        assert typing.get_origin(hints["group_by"]) is typing.NotRequired
        (group_by,) = typing.get_args(hints["group_by"])
        assert type(None) in typing.get_args(group_by)


class TestStubs:
    def test_the_stub_declares_the_extension(self):
        path = pathlib.Path(perspective.__file__).parent / "perspective.pyi"
        module = ast.parse(path.read_text(encoding="utf-8"))
        declared = {
            node.name: {x.name for x in node.body if isinstance(x, FUNCTIONS)}
            for node in module.body
            if isinstance(node, ast.ClassDef)
        }

        assert {"Client", "Table", "View", "AsyncClient"} <= set(declared)
        for name, methods in declared.items():
            members = vars(getattr(perspective.perspective, name))
            public = {x for x in members if not x.startswith("_")}
            assert {x for x in methods if not x.startswith("_")} == public, name
