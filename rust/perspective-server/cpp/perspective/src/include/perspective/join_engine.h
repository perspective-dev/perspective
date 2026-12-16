// ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
// ┃ ██████ ██████ ██████       █      █      █      █      █ █▄  ▀███ █       ┃
// ┃ ▄▄▄▄▄█ █▄▄▄▄▄ ▄▄▄▄▄█  ▀▀▀▀▀█▀▀▀▀▀ █ ▀▀▀▀▀█ ████████▌▐███ ███▄  ▀█ █ ▀▀▀▀▀ ┃
// ┃ █▀▀▀▀▀ █▀▀▀▀▀ █▀██▀▀ ▄▄▄▄▄ █ ▄▄▄▄▄█ ▄▄▄▄▄█ ████████▌▐███ █████▄   █ ▄▄▄▄▄ ┃
// ┃ █      ██████ █  ▀█▄       █ ██████      █      ███▌▐███ ███████▄ █       ┃
// ┣━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┫
// ┃ Copyright (c) 2017, the Perspective Authors.                              ┃
// ┃ ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ ┃
// ┃ This file is part of the Perspective library, distributed under the terms ┃
// ┃ of the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). ┃
// ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛

#pragma once

#include "perspective/exports.h"
#include "perspective/raw_types.h"
#include "perspective/scalar.h"
#include "perspective/schema.h"
#include "perspective/table.h"
#include "perspective/table_group.h"
#include <map>
#include <memory>
#include <string>
#include <tsl/hopscotch_map.h>
#include <tsl/hopscotch_set.h>
#include <perspective.pb.h>

namespace perspective::server {

struct JoinDef {
    std::string left_table_id;
    std::string right_table_id;
    std::string on_column;
    std::string right_on_column;
    proto::JoinType join_type;
};

struct MakeJoinResult {
    std::shared_ptr<Table> table;
    std::string error;

    bool
    ok() const {
        return error.empty();
    }
};

struct JoinCache {
    tsl::hopscotch_map<t_tscalar, std::vector<t_uindex>> right_index;
    std::vector<std::pair<t_tscalar, t_uindex>> right_entries;
    bool valid = false;
};

/**
 * @brief A join table's definition, the groups `t_join_guard` locks to
 * recompute it, and its cached right-side index.
 */
struct t_join {
    JoinDef def;
    t_table_group_ptr left_group;
    t_table_group_ptr right_group;
    t_table_group_ptr join_group;
    JoinCache cache;
};

class PERSPECTIVE_EXPORT JoinEngine {
public:
    using t_id = std::string;

    void register_join(const t_id& join_table_id, std::shared_ptr<t_join> join);
    void unregister_join(const t_id& join_table_id);
    bool is_join_table(const t_id& id) const;
    std::vector<t_id> get_dependent_join_tables(const t_id& source_table_id
    ) const;

    /**
     * @brief The join hosted as `join_table_id`, or null.
     */
    std::shared_ptr<t_join> get_join(const t_id& join_table_id) const;

    /**
     * @brief Drop the cached index of each join with `source_table_id` on its
     * right, which `guard` proves no recompute is reading.
     */
    void invalidate_right_index(
        const t_write_guard& guard, const t_id& source_table_id
    ) const;

    static MakeJoinResult make_join_table(
        const JoinDef& def, const Table& left_table, const Table& right_table
    );

    /**
     * @brief Replace `join_table`'s rows from its sources' current state,
     * while `guard` locks all three.
     */
    static void recompute(
        const t_join_guard& guard,
        t_join& join,
        const Table& left_table,
        const Table& right_table,
        Table& join_table
    );

private:
    static void build_right_index(
        JoinCache& cache,
        const Table& right_table,
        const std::string& on_column
    );

    tsl::hopscotch_map<t_id, std::shared_ptr<t_join>> m_joins;
    std::multimap<t_id, t_id> m_table_to_join_tables;
};

} // namespace perspective::server
