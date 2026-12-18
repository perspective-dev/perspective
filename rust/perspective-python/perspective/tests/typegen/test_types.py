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

import typing

import perspective.types as types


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

    def test_widget_options_are_the_widget_keywords(self):
        from perspective.widget import _TABLE_OPTIONS, PerspectiveWidgetOptions
        from perspective.widget.viewer.viewer_traitlets import PerspectiveTraitlets

        traits = set(PerspectiveTraitlets.class_trait_names(sync=True))
        internal = {"table_name", "server", "binding_mode", "version"}
        assert PerspectiveWidgetOptions.__optional_keys__ == (traits - internal) | set(
            _TABLE_OPTIONS
        )
