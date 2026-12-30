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

#include "google/protobuf/repeated_ptr_field.h"
#include "google/protobuf/struct.pb.h"
#include "perspective.pb.h"
#include "perspective/base.h"
#include "perspective/computed_expression.h"
#include "perspective/exception.h"
#include "perspective/pyutils.h"
#include "perspective/raw_types.h"
#include "perspective/scalar.h"
#include "perspective/sparse_tree.h"
#include "perspective/table.h"
#include "perspective/time.h"
#include "perspective/view.h"
#include "perspective/view_config.h"
#include "re2/re2.h"
#include <cctype>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <deque>
#include <limits>
#include <memory>
#include <optional>
#include <perspective/server.h>
#include <perspective/arrow_writer.h>
#include <perspective/residency.h>
#include <perspective/opfs.h>
#include <re2/stringpiece.h>
#include <string>
#include <tsl/hopscotch_map.h>
#include <unordered_map>
#include <tsl/ordered_map.h>
#include <vector>
#include <ctime>

#if defined(PSP_ENABLE_WASM) || defined(__linux__)
#include <malloc.h>
#include <dlfcn.h>
#endif

#if !defined(WIN32) && !defined(PSP_ENABLE_WASM)
#include <sys/resource.h>
#endif

namespace perspective {

static void
tscalar_to_proto(const t_tscalar& scalar, proto::Scalar* out) {
    if (scalar.is_none() || !scalar.is_valid()) {
        out->set_null(::google::protobuf::NullValue::NULL_VALUE);
    } else if (scalar.is_str()) {
        out->set_string(scalar.to_string());
    } else if (scalar.get_dtype() == DTYPE_BOOL) {
        out->set_bool_(scalar.as_bool());
    } else {
        out->set_float_(scalar.to_double());
    }
}

/// Encode a column path scalar as `View::write_scalar` does unformatted, so a
/// split value reaches a client in the same encoding as a cell of its type.
static void
column_path_scalar_to_proto(const t_tscalar& scalar, proto::Scalar* out) {
    if (scalar.is_none() || !scalar.is_valid()) {
        out->set_null(::google::protobuf::NullValue::NULL_VALUE);
        return;
    }

    switch (scalar.get_dtype()) {
        case DTYPE_BOOL:
            out->set_bool_(scalar.get<bool>());
            break;
        case DTYPE_STR:
            out->set_string(scalar.get<const char*>());
            break;
        case DTYPE_TIME:
            out->set_float_((double)scalar.get<std::int64_t>());
            break;
        case DTYPE_DATE:
            out->set_float_((double)scalar.get<t_date>().as_epoch_ms());
            break;
        case DTYPE_FLOAT32:
        case DTYPE_FLOAT64:
            if (scalar.is_nan()) {
                out->set_null(::google::protobuf::NullValue::NULL_VALUE);
            } else {
                out->set_float_(scalar.to_double());
            }

            break;
        default:
            out->set_float_(scalar.to_double());
            break;
    }
}

std::atomic<std::uint32_t> server::ProtoServer::m_client_id = 1;

template <>
std::shared_ptr<t_ctxunit>
make_context(
    std::shared_ptr<Table> table,
    std::shared_ptr<t_schema> schema,
    std::shared_ptr<t_view_config> view_config,
    const std::string& name
) {
    auto columns = view_config->get_columns();
    auto fterm = view_config->get_fterm();

    auto cfg = t_config(columns);
    auto ctx_unit = std::make_shared<t_ctxunit>(*schema, cfg);
    ctx_unit->init();

    auto pool = table->get_pool();
    auto gnode = table->get_gnode();

    pool->register_context(
        gnode->get_id(),
        name,
        UNIT_CONTEXT,
        reinterpret_cast<std::uintptr_t>(ctx_unit.get())
    );
    return ctx_unit;
}

template <>
std::shared_ptr<t_ctx0>
make_context(
    std::shared_ptr<Table> table,
    std::shared_ptr<t_schema> schema,
    std::shared_ptr<t_view_config> view_config,
    const std::string& name
) {
    auto columns = view_config->get_columns();
    auto filter_op = view_config->get_filter_op();
    auto fterm = view_config->get_source_fterm();
    auto sortspec = view_config->get_sortspec();
    auto expressions = view_config->get_used_expressions();

    auto cfg = t_config(
        columns,
        fterm,
        filter_op,
        expressions,
        view_config->get_source_windows()
    );
    cfg.set_backing_store(table->get_backing_store());
    cfg.set_renames(view_config->get_renames());
    auto ctx0 = std::make_shared<t_ctx0>(*schema, cfg);
    ctx0->init();
    ctx0->sort_by(sortspec);

    auto pool = table->get_pool();
    auto gnode = table->get_gnode();
    pool->register_context(
        gnode->get_id(),
        name,
        ZERO_SIDED_CONTEXT,
        reinterpret_cast<std::uintptr_t>(ctx0.get())
    );
    return ctx0;
}

template <>
std::shared_ptr<t_ctx1>
make_context(
    std::shared_ptr<Table> table,
    std::shared_ptr<t_schema> schema,
    std::shared_ptr<t_view_config> view_config,
    const std::string& name
) {
    auto row_pivots = view_config->get_row_pivot_sources();
    auto aggspecs = view_config->get_aggspecs();
    auto filter_op = view_config->get_filter_op();
    auto fterm = view_config->get_source_fterm();
    auto sortspec = view_config->get_sortspec();
    auto row_pivot_depth = view_config->get_row_pivot_depth();
    auto expressions = view_config->get_used_expressions();

    auto cfg = t_config(
        row_pivots,
        aggspecs,
        fterm,
        filter_op,
        expressions,
        view_config->get_source_windows()
    );
    cfg.set_backing_store(table->get_backing_store());
    auto ctx1 = std::make_shared<t_ctx1>(*schema, cfg);

    ctx1->init();
    ctx1->sort_by(sortspec);

    auto pool = table->get_pool();
    auto gnode = table->get_gnode();
    if (view_config->is_total_only()) {
        ctx1->set_total_only(true);
    } else if (view_config->is_leaves_only()) {
        ctx1->set_leaves_only(true);
    } else if (row_pivot_depth > -1) {
        ctx1->set_depth(row_pivot_depth - 1);
    } else {
        ctx1->set_depth(row_pivots.size());
    }

    pool->register_context(
        gnode->get_id(),
        name,
        ONE_SIDED_CONTEXT,
        reinterpret_cast<std::uintptr_t>(ctx1.get())
    );

    return ctx1;
}

template <>
std::shared_ptr<t_ctx2>
make_context(
    std::shared_ptr<Table> table,
    std::shared_ptr<t_schema> schema,
    std::shared_ptr<t_view_config> view_config,
    const std::string& name
) {
    bool column_only = view_config->is_column_only();
    auto row_pivots = view_config->get_row_pivot_sources();
    auto column_pivots = view_config->get_column_pivot_sources();
    auto aggspecs = view_config->get_aggspecs();
    auto filter_op = view_config->get_filter_op();
    auto fterm = view_config->get_source_fterm();
    auto sortspec = view_config->get_sortspec();
    auto col_sortspec = view_config->get_col_sortspec();
    auto row_pivot_depth = view_config->get_row_pivot_depth();
    auto column_pivot_depth = view_config->get_column_pivot_depth();
    auto expressions = view_config->get_used_expressions();

    bool split_rollup = view_config->is_split_rollup();
    t_totals total =
        (split_rollup || !sortspec.empty()) ? TOTALS_BEFORE : TOTALS_HIDDEN;

    auto cfg = t_config(
        row_pivots,
        column_pivots,
        aggspecs,
        total,
        fterm,
        filter_op,
        expressions,
        column_only,
        view_config->get_source_windows()
    );
    cfg.set_backing_store(table->get_backing_store());
    cfg.set_split_rollup(split_rollup);
    auto ctx2 = std::make_shared<t_ctx2>(*schema, cfg);

    ctx2->init();

    auto pool = table->get_pool();
    auto gnode = table->get_gnode();

    if (!sortspec.empty()) {
        ctx2->sort_by(sortspec);
    }

    if (!col_sortspec.empty()) {
        ctx2->column_sort_by(col_sortspec);
    }

    if (view_config->is_total_only()) {
        ctx2->set_total_only(true);
    } else if (view_config->is_leaves_only() && !column_only) {
        ctx2->set_leaves_only(true);
    } else if (row_pivot_depth > -1) {
        ctx2->set_depth(t_header::HEADER_ROW, row_pivot_depth - 1);
    } else {
        ctx2->set_depth(t_header::HEADER_ROW, row_pivots.size());
    }

    if (column_pivot_depth > -1) {
        ctx2->set_depth(t_header::HEADER_COLUMN, column_pivot_depth - 1);
    } else {
        ctx2->set_depth(t_header::HEADER_COLUMN, column_pivots.size());
    }

    pool->register_context(
        gnode->get_id(),
        name,
        TWO_SIDED_CONTEXT,
        reinterpret_cast<std::uintptr_t>(ctx2.get())
    );

    return ctx2;
}

struct ValidatedExpr {
    std::string expression_alias;
    std::string expression;
    std::string parse_expression_string;
    tsl::hopscotch_map<std::string, std::string> column_id_map;
};

static std::string
re_bool_to_str(std::string&& expression) {
    static const RE2 true_("true");
    static const RE2 false_("false");
    RE2::GlobalReplace(&expression, true_, "True");
    RE2::GlobalReplace(&expression, false_, "False");
    return std::move(expression);
}

template <typename Lambda>
static std::string
replace_with_re2(
    const std::string& input, const re2::RE2& pattern, Lambda replacer
) {
    std::string output;
    re2::StringPiece input_piece(input);

    PSP_VERBOSE_ASSERT1(
        pattern.NumberOfCapturingGroups() >= 2,
        "Must have at least two capturing groups"
    );

    std::string outer_match;
    std::string match;
    const char* previous_end = input.data();

    while (RE2::FindAndConsume(&input_piece, pattern, &outer_match, &match)) {
        // With the pattern /"(dolor)"/ the input piece will jump _past_ the
        // "dolor" match, so to maintain the text we skipped but didn't
        // explicitly exclude from the group, we need to subtract the size of
        // the match from the input piece to find the text before the match.

        // ↓↓↓↓↓↓↓↓↓↓↓↓ This would be lost otherwise
        // Lorem ipsum "dolor" sit amet, consectetur adipiscing elit.

        // Calculate the start of the actual match.
        // This unfortunately only works if nothing consumes
        // input _after_ the outer match.
        const char* match_start = input_piece.data() - outer_match.size();

        // Append the text that was consumed but is not part of the match
        output.append(previous_end, match_start - previous_end);

        // Apply the lambda function to the match and append the result
        output += replacer(outer_match, match);
        previous_end = input_piece.data();
    }

    output.append(previous_end, &*input.end() - previous_end);
    return output;
}

static auto
re_column_name_to_id(std::string&& expression, ValidatedExpr& validated_expr) {
    static const RE2 column_name("(\"(.*?[^\\\\])\")");
    static const RE2 escaped_double_quote(R"(\")");
    static const RE2 escaped_backslash(R"(\\)");

    std::string column_id;
    tsl::hopscotch_map<std::string, std::string> column_id_map;
    tsl::hopscotch_map<std::string, std::string> column_name_map;
    std::uint32_t running_cidx = 0;

    auto parsed_expression_string = replace_with_re2(
        expression,
        column_name,
        [&](const std::string& _, const std::string& cname) {
            if (!column_name_map.contains(cname)) {
                column_id = "COLUMN" + std::to_string(running_cidx);
                column_name_map[cname] = column_id;
                column_id_map[column_id] = cname;
            }

            running_cidx++;
            return column_name_map[cname];
        }
    );
    return std::tuple(parsed_expression_string, column_id_map);
}

/**
 * @brief Rewrite the bare `null` keyword (outside string literals) to the
 * `None` symbol-table constant, so ExprTK never applies its own `null` rules.
 */
static std::string
re_null_literal(std::string&& expression) {
    static const std::string keyword = "null";
    static const std::string replacement = "None";
    std::string out;
    out.reserve(expression.size());
    bool in_string = false;
    std::size_t i = 0;

    auto is_word = [](char c) {
        return (std::isalnum(static_cast<unsigned char>(c)) != 0) || c == '_';
    };

    while (i < expression.size()) {
        const char c = expression[i];

        if (in_string) {
            out += c;
            if (c == '\\' && i + 1 < expression.size()) {
                out += expression[i + 1];
                i += 2;
                continue;
            }
            if (c == '\'') {
                in_string = false;
            }
            ++i;
            continue;
        }

        if (c == '\'') {
            in_string = true;
            out += c;
            ++i;
            continue;
        }

        const bool at_word_start = i == 0 || !is_word(expression[i - 1]);
        const bool matches =
            at_word_start && expression.compare(i, keyword.size(), keyword) == 0
            && (i + keyword.size() == expression.size()
                || !is_word(expression[i + keyword.size()]));

        if (matches) {
            out += replacement;
            i += keyword.size();
            continue;
        }

        out += c;
        ++i;
    }

    return out;
}

static auto
re_intern_strings(std::string&& expression) {
    static const RE2 intern_string("('.*?[^\\\\]')");
    RE2::GlobalReplace(&expression, intern_string, "intern(\\1)");
    return expression;
}

static auto
re_unintern_some_exprs(std::string&& expression) {
    static const RE2 interned_param(
        "(?:match|match_all|search|indexof|replace|replace_all|contains)\\("
        "(?:.*?,\\s*(intern\\(('.*?')\\)))"
    );
    static const RE2 intern_match("intern\\(('.*?')\\)");

    auto parsed_expression_string = replace_with_re2(
        expression,
        interned_param,
        [&](const std::string& outer_match, const std::string& inner_match) {
            LOG_DEBUG("UNINTERNING: " << inner_match);
            std::string out = inner_match;
            return out;
        }
    );

    return parsed_expression_string;
};

template <typename F>
static std::vector<ValidatedExpr>
parse_expression_strings(const F& column_expr) {
    // assert that F has an operator[] that takes a string and returns a string
    static_assert(std::is_same_v<
                  decltype(std::declval<F>()[std::declval<const std::string&>()]
                  ),
                  std::string&>);
    std::vector<ValidatedExpr> validated_exprs;
    for (const auto& [colname, expr] : column_expr) {
        // TODO: Remove
        ValidatedExpr validated_expr;
        validated_expr.expression = expr;
        validated_expr.expression_alias = colname;
        validated_expr.parse_expression_string = expr;

        LOG_DEBUG(
            "Before preprocessing: " << validated_expr.parse_expression_string
        );

        validated_expr.parse_expression_string =
            re_bool_to_str(std::move(validated_expr.parse_expression_string));

        std::tie(
            validated_expr.parse_expression_string, validated_expr.column_id_map
        ) =
            re_column_name_to_id(
                std::move(validated_expr.parse_expression_string),
                validated_expr
            );

        validated_expr.parse_expression_string = re_null_literal(
            std::move(validated_expr.parse_expression_string)
        );

        validated_expr.parse_expression_string =
            re_intern_strings(std::move(validated_expr.parse_expression_string)
            );

        validated_expr.parse_expression_string = re_unintern_some_exprs(
            std::move(validated_expr.parse_expression_string)
        );

        LOG_DEBUG(
            "After preprocessing: " << validated_expr.parse_expression_string
        );

        validated_exprs.emplace_back(std::move(validated_expr));
    }
    return validated_exprs;
}

} // namespace perspective

namespace perspective::server {

/**
 * @brief Map the wire `compression` name to the IPC codec: `"lz4"`,
 * `"zstd"`, or empty for none; any other name is a request error.
 */
static t_arrow_compression
parse_arrow_compression(const std::string& name) {
    if (name.empty()) {
        return t_arrow_compression::NONE;
    }

    if (name == "lz4") {
        return t_arrow_compression::LZ4;
    }

    if (name == "zstd") {
        return t_arrow_compression::ZSTD;
    }

    PSP_COMPLAIN_AND_ABORT(
        "Unknown `compression` \"" + name + "\", expected \"lz4\" or \"zstd\""
    );
    return t_arrow_compression::NONE;
}
t_table_group_ptr
ServerResources::get_table_group(const t_id& id) const {
    return m_tables.at(id).m_group;
}

t_table_group_ptr
ServerResources::get_view_group(const t_id& view_id) const {
    return get_table_group(get_table_id_for_view(view_id));
}

t_table_group_ptr
ServerResources::find_table_group(const t_id& id) const {
    auto iter = m_tables.find(id);
    return iter == m_tables.end() ? nullptr : iter->second.m_group;
}

t_table_group_ptr
ServerResources::find_view_group(const t_id& view_id) const {
    auto iter = m_view_to_table.find(view_id);
    return iter == m_view_to_table.end() ? nullptr
                                         : find_table_group(iter->second);
}

bool
ServerResources::host_table(
    const t_id& id,
    std::shared_ptr<Table> table,
    const t_table_group_ptr& group
) {
    return m_tables.emplace(id, t_hosted_table{std::move(table), group}).second;
}

void
ServerResources::host_view(
    const t_write_guard& guard,
    const std::uint32_t& client_id,
    const t_id& id,
    const t_id& table_id,
    std::shared_ptr<ErasedView> view
) {
    PSP_VERBOSE_ASSERT(
        find_table_group(table_id) == guard.group(), "Table is not locked"
    );
    m_view_to_table.emplace(id, table_id);
    m_table_to_view.emplace(table_id, id);
    m_views.emplace(id, std::move(view));
    if (!m_client_to_view.contains(client_id)) {
        std::vector vec{id};
        m_client_to_view.emplace(client_id, vec);
    } else {
        m_client_to_view[client_id].emplace_back(id);
    }
}

std::shared_ptr<Table>
ServerResources::find_table(const t_write_guard& guard, const t_id& id) const {
    auto iter = m_tables.find(id);
    if (iter == m_tables.end() || iter->second.m_group != guard.group()) {
        return nullptr;
    }

    return iter->second.m_table;
}

std::shared_ptr<const Table>
ServerResources::find_table(const t_group_guard& guard, const t_id& id) const {
    auto iter = m_tables.find(id);
    if (iter == m_tables.end() || iter->second.m_group != guard.group()) {
        return nullptr;
    }

    return iter->second.m_table;
}

std::shared_ptr<Table>
ServerResources::get_table(const t_write_guard& guard, const t_id& id) const {
    auto table = find_table(guard, id);
    if (!table) {
        throw std::out_of_range("Couldn't find key.");
    }

    return table;
}

std::shared_ptr<const Table>
ServerResources::get_table(const t_group_guard& guard, const t_id& id) const {
    auto table = find_table(guard, id);
    if (!table) {
        throw std::out_of_range("Couldn't find key.");
    }

    return table;
}

t_decoder
ServerResources::get_decoder(const t_ingest_guard& guard, const t_id& id)
    const {
    const auto& hosted = m_tables.at(id);
    if (hosted.m_group != guard.group()) {
        throw std::out_of_range("Couldn't find key.");
    }

    return t_decoder(hosted.m_table);
}

std::vector<ServerResources::t_id>
ServerResources::get_table_ids() const {
    std::vector<t_id> vec;
    for (auto const& imap : m_tables) {
        if (!m_deleted_tables.contains(imap.first)) {
            vec.push_back(imap.first);
        }
    }

    return vec;
}

std::shared_ptr<const Table>
ServerResources::get_table_for_view(
    const t_group_guard& guard, const t_id& view_id
) const {
    return get_table(guard, get_table_id_for_view(view_id));
}

ServerResources::t_id
ServerResources::get_table_id_for_view(const t_id& view_id) const {
    if (!m_view_to_table.contains(view_id)) {
        throw PerspectiveViewNotFoundException();
    }

    return m_view_to_table.at(view_id);
}

std::vector<ServerResources::t_id>
ServerResources::get_view_ids(const t_id& table_id) const {
    std::vector<t_id> out;
    auto range = m_table_to_view.equal_range(table_id);
    for (auto it = range.first; it != range.second; ++it) {
        out.push_back(it->second);
    }
    return out;
}

bool
ServerResources::has_view(const t_id& id) const {
    return m_views.contains(id);
}

bool
ServerResources::has_table(const t_id& id) const {
    return m_tables.contains(id);
}

std::shared_ptr<ErasedView>
ServerResources::get_view(const t_write_guard& guard, const t_id& id) const {
    auto iter = m_views.find(id);
    if (iter == m_views.end() || find_view_group(id) != guard.group()) {
        throw PerspectiveViewNotFoundException();
    }

    return iter->second;
}

std::shared_ptr<const ErasedView>
ServerResources::get_view(const t_group_guard& guard, const t_id& id) const {
    auto iter = m_views.find(id);
    if (iter == m_views.end() || find_view_group(id) != guard.group()) {
        throw PerspectiveViewNotFoundException();
    }

    return iter->second;
}

std::shared_ptr<ErasedView>
ServerResources::delete_view(
    const t_write_guard& guard, const std::uint32_t& client_id, const t_id& id
) {
    auto view = get_view(guard, id);
    auto table_id = m_view_to_table.at(id);
    m_views.erase(id);
    m_view_to_table.erase(id);
    auto& vec = m_client_to_view[client_id];
    vec.erase(std::remove(vec.begin(), vec.end(), id), vec.end());
    auto range = m_table_to_view.equal_range(table_id);
    for (auto it = range.first; it != range.second;) {
        if (it->second == id) {
            it = m_table_to_view.erase(it);
        } else {
            ++it;
        }
    }

    m_view_on_update_subs.erase(id);
    m_view_on_delete_subs.erase(id);
    m_view_on_remove_subs.erase(id);
    if (auto table = find_table(guard, table_id)) {
        table->get_gnode()->set_removes_enabled(
            table_has_on_remove_subs(table_id)
        );
    }

    return view;
}

std::shared_ptr<Table>
ServerResources::delete_table(const t_id& id) {
    auto iter = m_tables.find(id);
    if (iter == m_tables.end()) {
        return nullptr;
    }

    if (table_has_views(id)) {
        PSP_COMPLAIN_AND_ABORT("Cannot delete table with views");
    }

    auto table = iter->second.m_table;
    m_tables.erase(iter);
    m_table_metadata.erase(id);
    m_dirty_tables.erase(id);
    m_deleted_tables.erase(id);
    return table;
}

std::optional<proto::TableMetadata>
ServerResources::get_table_metadata(const t_id& table_id) const {
    auto iter = m_table_metadata.find(table_id);
    if (iter == m_table_metadata.end()) {
        return std::nullopt;
    }

    return iter->second;
}

void
ServerResources::host_table_metadata(
    const t_id& table_id, proto::TableMetadata metadata
) {
    if (metadata.has_description() && metadata.description().empty()) {
        metadata.clear_description();
    }

    auto* columns = metadata.mutable_columns();
    for (auto iter = columns->begin(); iter != columns->end();) {
        if (iter->second.has_description()
            && !iter->second.description().empty()) {
            ++iter;
        } else {
            iter = columns->erase(iter);
        }
    }

    if (metadata.has_description() || !metadata.columns().empty()) {
        m_table_metadata[table_id] = std::move(metadata);
    } else {
        m_table_metadata.erase(table_id);
    }
}

void
ServerResources::inherit_column_metadata(
    const t_id& table_id, const t_id& source_id
) {
    auto iter = m_table_metadata.find(source_id);
    if (iter == m_table_metadata.end()) {
        return;
    }

    const auto source = iter->second.columns();
    const auto schema = m_tables.at(table_id).m_table->get_schema();
    auto& target = m_table_metadata[table_id];
    for (const auto& [name, value] : source) {
        if (schema.has_column(name) && !target.columns().contains(name)) {
            (*target.mutable_columns())[name] = value;
        }
    }

    if (!target.has_description() && target.columns().empty()) {
        m_table_metadata.erase(table_id);
    }
}

void
ServerResources::fill_hosted_tables(
    proto::GetHostedTablesResp* resp, bool metadata
) const {
    auto* infos = resp->mutable_table_infos();
    for (const auto& name : get_table_ids()) {
        auto* info = infos->Add();
        info->set_entity_id(name);
        const auto& table = m_tables.at(name).m_table;
        for (const auto& column : table->get_index()) {
            info->add_index(column);
        }

        if (table->get_limit() != std::numeric_limits<int>::max()) {
            info->set_limit(table->get_limit());
        }

        if (metadata) {
            if (auto value = get_table_metadata(name)) {
                *info->mutable_metadata() = std::move(*value);
            }
        }
    }
}

void
DerivedTableEngine::register_table(
    const t_id& view_id,
    const t_id& table_id,
    std::shared_ptr<t_derived_source> source
) {
    m_view_to_tables.emplace(view_id, table_id);
    m_tables[table_id] = t_entry{view_id, std::move(source)};
}

void
DerivedTableEngine::unregister_table(const t_id& table_id) {
    auto iter = m_tables.find(table_id);
    if (iter == m_tables.end()) {
        return;
    }

    auto range = m_view_to_tables.equal_range(iter->second.m_view_id);
    for (auto it = range.first; it != range.second; ++it) {
        if (it->second == table_id) {
            m_view_to_tables.erase(it);
            break;
        }
    }

    iter->second.m_source->detach();
    m_tables.erase(iter);
}

bool
DerivedTableEngine::has_dependents(const t_id& view_id) const {
    return m_view_to_tables.find(view_id) != m_view_to_tables.end();
}

std::optional<DerivedTableEngine::t_id>
DerivedTableEngine::parent_view_of(const t_id& table_id) const {
    auto iter = m_tables.find(table_id);
    if (iter == m_tables.end()) {
        return std::nullopt;
    }

    return iter->second.m_view_id;
}

std::vector<
    std::pair<DerivedTableEngine::t_id, std::shared_ptr<t_derived_source>>>
DerivedTableEngine::get_dependents(const t_id& view_id) const {
    std::vector<std::pair<t_id, std::shared_ptr<t_derived_source>>> rval;
    auto range = m_view_to_tables.equal_range(view_id);
    for (auto it = range.first; it != range.second; ++it) {
        rval.emplace_back(it->second, m_tables.at(it->second).m_source);
    }

    return rval;
}

void
ServerResources::create_table_on_delete_sub(
    const t_id& table_id, Subscription sub_id
) {
    if (!m_table_on_delete_subs.contains(table_id)) {
        m_table_on_delete_subs[table_id] = {sub_id};
    } else {
        m_table_on_delete_subs[table_id].push_back(sub_id);
    }
}

std::vector<Subscription>
ServerResources::get_table_on_delete_sub(const t_id& table_id) const {
    if (!m_table_on_delete_subs.contains(table_id)) {
        return {};
    }
    return m_table_on_delete_subs.at(table_id);
}

void
ServerResources::remove_table_on_delete_sub(
    const t_id& table_id,
    const std::uint32_t sub_id,
    const std::uint32_t client_id
) {
    auto& subs = m_table_on_delete_subs[table_id];
    for (auto sub = subs.begin(); sub != subs.end();) {
        if (sub->id == sub_id && sub->client_id == client_id) {
            subs.erase(sub);
            break;
        }

        ++sub;
    }
}

void
ServerResources::create_view_on_remove_sub(
    const t_id& view_id, Subscription sub
) {
    if (!m_view_on_remove_subs.contains(view_id)) {
        m_view_on_remove_subs[view_id] = {sub};
    } else {
        m_view_on_remove_subs[view_id].push_back(sub);
    }
}

std::vector<Subscription>
ServerResources::get_view_on_remove_sub(const t_id& view_id) const {
    if (!m_view_on_remove_subs.contains(view_id)) {
        return {};
    }
    return m_view_on_remove_subs.at(view_id);
}

void
ServerResources::remove_view_on_remove_sub(
    const t_id& view_id,
    const std::uint32_t sub_id,
    const std::uint32_t client_id
) {
    if (!m_view_on_remove_subs.contains(view_id)) {
        return;
    }

    auto& subs = m_view_on_remove_subs.at(view_id);
    for (auto sub = subs.begin(); sub != subs.end();) {
        if (sub->id == sub_id && sub->client_id == client_id) {
            subs.erase(sub);
            break;
        }

        ++sub;
    }
}

bool
ServerResources::table_has_on_remove_subs(const t_id& table_id) const {
    auto range = m_table_to_view.equal_range(table_id);
    for (auto it = range.first; it != range.second; ++it) {
        auto subs = m_view_on_remove_subs.find(it->second);
        auto view = m_views.find(it->second);
        if (subs != m_view_on_remove_subs.end() && !subs->second.empty()
            && view != m_views.end() && view->second->sides() == 0) {
            return true;
        }
    }

    return false;
}

void
ServerResources::create_view_on_delete_sub(
    const t_id& view_id, Subscription sub
) {
    if (!m_view_on_delete_subs.contains(view_id)) {
        m_view_on_delete_subs[view_id] = {sub};
    } else {
        m_view_on_delete_subs[view_id].push_back(sub);
    }
}

std::vector<Subscription>
ServerResources::get_view_on_delete_sub(const t_id& view_id) const {
    if (!m_view_on_delete_subs.contains(view_id)) {
        return {};
    }

    return m_view_on_delete_subs.at(view_id);
}

void
ServerResources::remove_view_on_delete_sub(
    const t_id& view_id,
    const std::uint32_t sub_id,
    const std::uint32_t client_id
) {
    if (!m_view_on_delete_subs.contains(view_id)) {
        m_view_on_delete_subs[view_id] = {};
    }

    auto& subs = m_view_on_delete_subs.at(view_id);
    for (auto sub = subs.begin(); sub != subs.end();) {
        if (sub->id == sub_id && sub->client_id == client_id) {
            subs.erase(sub);
            break;
        }

        ++sub;
    }
}

void
ServerResources::create_view_on_update_sub(
    const t_id& view_id, Subscription sub
) {
    if (!m_view_on_update_subs.contains(view_id)) {
        m_view_on_update_subs[view_id] = {sub};
    } else {
        m_view_on_update_subs[view_id].push_back(sub);
    }
}

std::vector<Subscription>
ServerResources::get_view_on_update_sub(const t_id& view_id) const {
    if (!m_view_on_update_subs.contains(view_id)) {
        return {};
    }

    return m_view_on_update_subs.at(view_id);
}

void
ServerResources::remove_view_on_update_sub(
    const t_id& view_id, std::uint32_t sub_id, std::uint32_t client_id
) {
    if (m_view_on_update_subs.find(view_id) != m_view_on_update_subs.end()) {
        auto& subs = m_view_on_update_subs[view_id];
        subs.erase(
            std::remove_if(
                subs.begin(),
                subs.end(),
                [sub_id, client_id](const Subscription& sub) {
                    return sub.id == sub_id && sub.client_id == client_id;
                }
            ),
            subs.end()
        );
    }
}

void
ServerResources::create_on_hosted_tables_update_sub(Subscription sub) {
    m_on_hosted_tables_update_subs.push_back(sub);
}

std::vector<Subscription>
ServerResources::get_on_hosted_tables_update_sub() const {
    return m_on_hosted_tables_update_subs;
}

void
ServerResources::remove_on_hosted_tables_update_sub(
    std::uint32_t sub_id, std::uint32_t client_id
) {
    m_on_hosted_tables_update_subs.erase(
        std::remove_if(
            m_on_hosted_tables_update_subs.begin(),
            m_on_hosted_tables_update_subs.end(),
            [sub_id, client_id](const Subscription& sub) {
                return sub.id == sub_id && sub.client_id == client_id;
            }
        ),
        m_on_hosted_tables_update_subs.end()
    );
}

void
ServerResources::mark_table_dirty(const t_write_guard& guard, const t_id& id) {
    if (find_table(guard, id)) {
        m_dirty_tables.insert(id);
    }
}

void
ServerResources::mark_table_clean(const t_write_guard& guard, const t_id& id) {
    if (find_table(guard, id)) {
        m_dirty_tables.erase(id);
    }
}

bool
ServerResources::is_table_dirty(const t_id& id) const {
    return m_dirty_tables.contains(id);
}

std::vector<std::pair<ServerResources::t_id, t_table_group_ptr>>
ServerResources::get_dirty_tables() const {
    std::vector<std::pair<t_id, t_table_group_ptr>> out;
    for (const auto& id : m_dirty_tables) {
        out.emplace_back(id, get_table_group(id));
    }

    return out;
}

std::vector<ServerResources::t_id>
ServerResources::get_client_view_ids(std::uint32_t client_id) const {
    auto iter = m_client_to_view.find(client_id);
    if (iter == m_client_to_view.end()) {
        return {};
    }

    return iter->second;
}

void
ServerResources::drop_client_subs(std::uint32_t client_id) {
    auto& subs = m_on_hosted_tables_update_subs;
    subs.erase(
        std::remove_if(
            subs.begin(),
            subs.end(),
            [client_id](const Subscription& item) {
                return item.client_id == client_id;
            }
        ),
        subs.end()
    );
}

bool
ServerResources::table_has_views(const t_id& table_id) const {
    return m_table_to_view.find(table_id) != m_table_to_view.end();
}

void
ServerResources::mark_table_deleted(
    const t_id& table_id, std::uint32_t client_id, std::uint32_t msg_id
) {
    m_deleted_tables[table_id] = Subscription{msg_id, client_id};
}

std::optional<Subscription>
ServerResources::get_ready_delete(const t_id& table_id) const {
    auto iter = m_deleted_tables.find(table_id);
    if (iter == m_deleted_tables.end() || table_has_views(table_id)) {
        return std::nullopt;
    }

    return iter->second;
}

bool
t_decoder::is_derived() const {
    return m_table->is_derived();
}

std::unique_ptr<t_data_table>
t_decoder::decode_update(const proto::MakeTableData& data) const {
    switch (data.data_case()) {
        case proto::MakeTableData::kFromArrow:
            return m_table->decode_arrow(data.from_arrow());
        case proto::MakeTableData::kFromCsv:
            return m_table->decode_csv(data.from_csv());
        case proto::MakeTableData::kFromRows:
            return m_table->decode_rows(data.from_rows());
        case proto::MakeTableData::kFromCols:
            return m_table->decode_cols(data.from_cols());
        case proto::MakeTableData::kFromNdjson:
            return m_table->decode_ndjson(data.from_ndjson());
        default:
            PSP_COMPLAIN_AND_ABORT("MakeTableReq malformed");
            return nullptr;
    }
}

std::unique_ptr<t_data_table>
t_decoder::decode_replace(const proto::MakeTableData& data) const {
    switch (data.data_case()) {
        case proto::MakeTableData::kFromArrow:
            return m_table->decode_arrow(data.from_arrow());
        case proto::MakeTableData::kFromCsv:
            return m_table->decode_csv(data.from_csv());
        case proto::MakeTableData::kFromRows:
            return m_table->decode_rows(data.from_rows());
        case proto::MakeTableData::kFromCols:
            return m_table->decode_cols(data.from_cols());
        default:
            PSP_COMPLAIN_AND_ABORT("TableReplaceReq malformed");
            return nullptr;
    }
}

std::unique_ptr<t_data_table>
t_decoder::decode_remove(const proto::MakeTableData& data) const {
    switch (data.data_case()) {
        case proto::MakeTableData::kFromCols:
            return m_table->decode_remove_cols(data.from_cols());
        case proto::MakeTableData::kFromRows:
            return m_table->decode_remove_rows(data.from_rows());
        case proto::MakeTableData::kFromArrow:
            return m_table->decode_remove_arrow(data.from_arrow());
        default:
            PSP_COMPLAIN_AND_ABORT("remove malformed");
            return nullptr;
    }
}

void
t_outbox::emit(std::uint32_t client_id, const proto::Response& resp) {
    std::string data = resp.SerializeAsString();
    if (m_sink.m_enqueue != nullptr
        && m_sink.m_enqueue(
            m_sink.m_context, client_id, data.data(), data.size()
        )) {
        return;
    }

    m_batch.push_back({std::move(data), client_id});
}

std::vector<ProtoServerResp<std::string>>
t_outbox::take() {
    return std::move(m_batch);
}

void
t_changed_tables::insert(const ServerResources::t_id& id) {
    m_ids.push_back(id);
}

std::uint32_t
ProtoServer::new_session() {
    if (m_cpu_time_start.load().time_since_epoch().count() == 0) {
        m_cpu_time_start = std::chrono::high_resolution_clock::now();
    }

    return m_client_id++;
}

void
ProtoServer::close_session(const std::uint32_t client_id) {
    const auto start = std::chrono::high_resolution_clock::now();
    const auto scope = t_residency_manager::inst().enter_request();
    const auto view_ids = m_resources.read()->get_client_view_ids(client_id);
    for (const auto& view_id : view_ids) {
        const auto group = m_resources.read()->find_view_group(view_id);
        if (!group) {
            continue;
        }

        const t_write_guard guard(group);
        if (m_resources.read()->find_view_group(view_id) == group) {
            const auto view =
                m_resources.write()->delete_view(guard, client_id, view_id);
        }
    }

    m_resources.write()->drop_client_subs(client_id);
    const auto end = std::chrono::high_resolution_clock::now();
    m_cpu_time +=
        std::chrono::duration_cast<std::chrono::milliseconds>(end - start)
            .count();
}

void
ProtoServer::set_response_sink(const t_response_sink& sink) {
    m_sink = sink;
}

template <typename F>
void
ProtoServer::report_errors(
    t_outbox& out,
    std::uint32_t client_id,
    std::uint32_t msg_id,
    const std::string& entity_id,
    F&& f
) {
    proto::Response resp;
    try {
        f();
        return;
    } catch (const PerspectiveViewNotFoundException& e) {
        auto* err = resp.mutable_server_error();
        err->set_status_code(proto::StatusCode::VIEW_NOT_FOUND);
        err->set_message(e.what());
    } catch (const std::exception& e) {
        resp.mutable_server_error()->set_message(e.what());
    } catch (...) {
        resp.mutable_server_error()->set_message("Unknown exception");
    }

    resp.set_msg_id(msg_id);
    resp.set_entity_id(entity_id);
    out.emit(client_id, resp);
}

std::vector<ProtoServerResp<std::string>>
ProtoServer::handle_request(
    std::uint32_t client_id, const std::string_view& data
) {
    const auto start = std::chrono::high_resolution_clock::now();
    proto::Request req_env;
    req_env.ParseFromArray(data.data(), data.size());
    t_outbox out(m_sink);
    t_changed_tables changed;
    const auto msg_id = req_env.msg_id();
    const auto entity_id = req_env.entity_id();
    {
        const auto scope = t_residency_manager::inst().enter_request();
        report_errors(out, client_id, msg_id, entity_id, [&]() {
            _handle_request(client_id, std::move(req_env), changed, out);
        });

        report_errors(out, client_id, 0, "", [&]() {
            step_joins(std::move(changed), out);
        });
    }

    const auto end = std::chrono::high_resolution_clock::now();
    m_cpu_time +=
        std::chrono::duration_cast<std::chrono::milliseconds>(end - start)
            .count();

#ifndef PSP_ENABLE_WASM
    // Request safepoint: the response is fully serialized, so no raw column
    // pointer is live. Trim resident disk-backed buffers to the memory budget.
    // Native (mmap) evicts inline here. On WASM/OPFS eviction needs an async
    // handle-open step, so the JS engine drives it (`prepare`/open/`commit`)
    // after this synchronous call returns — see `engine.ts`/the poly.
    t_residency_manager::inst().safepoint();
#endif

    return out.take();
}

std::vector<ProtoServerResp<std::string>>
ProtoServer::poll() {
    const auto start = std::chrono::high_resolution_clock::now();
    t_outbox out(m_sink);
    t_changed_tables changed;
    {
        const auto scope = t_residency_manager::inst().enter_request();
        const auto dirty = m_resources.read()->get_dirty_tables();
        for (const auto& table : dirty) {
            report_errors(out, 0, 0, "", [&]() {
                const t_write_guard guard(table.second);
                if (m_resources.read()->is_table_dirty(table.first)) {
                    flush(guard, table.first, changed, out);
                }
            });
        }

        report_errors(out, 0, 0, "", [&]() {
            step_joins(std::move(changed), out);
        });
    }

    const auto end = std::chrono::high_resolution_clock::now();
    m_cpu_time +=
        std::chrono::duration_cast<std::chrono::milliseconds>(end - start)
            .count();

    // Request safepoint (see `handle_request`).
#ifndef PSP_ENABLE_WASM
    t_residency_manager::inst().safepoint();
#endif

    return out.take();
}

// WASM/OPFS safepoint, driven from JS so the async OPFS handle-open step can run
// between the two synchronous phases. `prepare` selects victims, the JS driver
// opens each `residency_victim_fname(i)` handle, then `commit` flushes + frees.
std::size_t
ProtoServer::residency_prepare() {
    return t_residency_manager::inst().prepare();
}

const char*
ProtoServer::residency_victim_fname(std::size_t i) {
    return t_residency_manager::inst().victim_fname(i);
}

void
ProtoServer::residency_commit() {
    t_residency_manager::inst().commit();
}

proto::ColumnType
dtype_to_column_type(const t_dtype& t) {
    switch (t) {
        case t_dtype::DTYPE_BOOL:
            return proto::ColumnType::BOOLEAN;
        case t_dtype::DTYPE_UINT8:
        case t_dtype::DTYPE_UINT16:
        case t_dtype::DTYPE_UINT32:
        case t_dtype::DTYPE_UINT64:
        case t_dtype::DTYPE_INT8:
        case t_dtype::DTYPE_INT16:
        case t_dtype::DTYPE_INT32:
        case t_dtype::DTYPE_INT64:
            return proto::ColumnType::INTEGER;
        case t_dtype::DTYPE_FLOAT32:
        case t_dtype::DTYPE_FLOAT64:
            return proto::ColumnType::FLOAT;
        case t_dtype::DTYPE_STR:
            return proto::ColumnType::STRING;
        case t_dtype::DTYPE_DATE:
            return proto::ColumnType::DATE;
        case t_dtype::DTYPE_TIME:
            return proto::ColumnType::DATETIME;
        default:
            PSP_COMPLAIN_AND_ABORT("Invalid type " + dtype_to_str(t));
            return proto::ColumnType::STRING;
    }
}

t_dtype
column_type_to_dtype(const proto::ColumnType& t) {
    switch (t) {
        case proto::ColumnType::BOOLEAN:
            return t_dtype::DTYPE_BOOL;
        case proto::ColumnType::FLOAT:
            return t_dtype::DTYPE_FLOAT64;
        case proto::ColumnType::INTEGER:
            return t_dtype::DTYPE_INT32;
        case proto::ColumnType::DATE:
            return t_dtype::DTYPE_DATE;
        case proto::ColumnType::DATETIME:
            return t_dtype::DTYPE_TIME;
        case proto::ColumnType::STRING:
            return t_dtype::DTYPE_STR;
        default:
            PSP_COMPLAIN_AND_ABORT("Invalid column type");
            return t_dtype::DTYPE_STR;
    }
}

struct ValidViewPort {
    std::uint32_t start_row;
    std::uint32_t end_row;
    std::uint32_t start_col;
    std::uint32_t end_col;
};

static ValidViewPort
parse_format_options(
    const proto::ViewPort& viewport,
    std::uint32_t num_columns,
    std::uint32_t num_rows,
    std::uint32_t sides,
    bool column_only,
    std::uint32_t num_hidden,
    std::uint32_t viewport_top = 0,
    std::uint32_t viewport_left = 0,
    std::uint32_t viewport_height = 0,
    std::uint32_t viewport_width = 0
) {
    ValidViewPort out;
    out.start_row =
        viewport.has_start_row() ? viewport.start_row() : viewport_top;
    out.start_col =
        viewport.has_start_col() ? viewport.start_col() : viewport_left;

    std::uint32_t max_cols = num_columns + (sides == 0 ? 0 : 1);
    std::uint32_t max_rows = num_rows;
    std::uint32_t psp_offset = sides > 0 || column_only ? 1 : 0;

    out.end_row = std::min(
        max_rows,
        viewport.has_end_row()
            ? viewport.end_row()
            : (viewport_height != 0 ? out.start_row + viewport_height : max_rows
            )
    );

    out.end_col = std::min(
        max_cols,
        viewport.has_end_col()
            ? viewport.end_col() + psp_offset
            : (viewport_width != 0 ? out.start_col + viewport_width : max_cols)
    );

    return out;
}

/**
 * @brief Which lock a request is handled under.
 */
enum t_access {
    ACCESS_REGISTRY,
    ACCESS_TABLE_READ,
    ACCESS_TABLE_WRITE,
    ACCESS_TABLE_UNCHECKED,
    ACCESS_TABLE_INGEST,
    ACCESS_VIEW_READ,
    ACCESS_VIEW_WRITE,
    ACCESS_VIEW_UNCHECKED,
    ACCESS_MAKE_TABLE,
    ACCESS_MAKE_JOIN_TABLE
};

static t_access
access_mode(const proto::Request::ClientReqCase proto_case) {
    using ReqCase = proto::Request::ClientReqCase;

    switch (proto_case) {
        case ReqCase::kGetFeaturesReq:
        case ReqCase::kGetHostedTablesReq:
        case ReqCase::kRemoveHostedTablesUpdateReq:
        case ReqCase::kServerSystemInfoReq:
            return ACCESS_REGISTRY;
        case ReqCase::kTableSizeReq:
        case ReqCase::kTableSchemaReq:
            return ACCESS_TABLE_READ;
        case ReqCase::kTableMakePortReq:
        case ReqCase::kTableMakeViewReq:
        case ReqCase::kTableDescribeReq:
            return ACCESS_TABLE_WRITE;
        case ReqCase::kTableOnDeleteReq:
        case ReqCase::kTableRemoveDeleteReq:
        case ReqCase::kTableDeleteReq:
            return ACCESS_TABLE_UNCHECKED;
        case ReqCase::kTableUpdateReq:
        case ReqCase::kTableRemoveReq:
        case ReqCase::kTableReplaceReq:
            return ACCESS_TABLE_INGEST;
        case ReqCase::kViewDimensionsReq:
        case ReqCase::kViewToColumnsStringReq:
        case ReqCase::kViewToCsvReq:
        case ReqCase::kViewToRowsStringReq:
        case ReqCase::kViewToNdjsonStringReq:
        case ReqCase::kViewToArrowReq:
        case ReqCase::kViewSchemaReq:
        case ReqCase::kViewExpressionSchemaReq:
        case ReqCase::kViewGetMinMaxReq:
        case ReqCase::kViewGetConfigReq:
        case ReqCase::kViewColumnPathsReq:
            return ACCESS_VIEW_READ;
        case ReqCase::kViewDeleteReq:
        case ReqCase::kViewCollapseReq:
        case ReqCase::kViewExpandReq:
        case ReqCase::kViewSetDepthReq:
        case ReqCase::kViewOnUpdateReq:
            return ACCESS_VIEW_WRITE;
        case ReqCase::kViewRemoveOnUpdateReq:
        case ReqCase::kViewOnDeleteReq:
        case ReqCase::kViewRemoveDeleteReq:
        case ReqCase::kViewOnRemoveReq:
        case ReqCase::kViewRemoveOnRemoveReq:
            return ACCESS_VIEW_UNCHECKED;
        case ReqCase::kMakeTableReq:
            return ACCESS_MAKE_TABLE;
        case ReqCase::kMakeJoinTableReq:
            return ACCESS_MAKE_JOIN_TABLE;
        case proto::Request::CLIENT_REQ_NOT_SET:
            throw std::runtime_error("Unhandled request type 2");
    }
    throw std::runtime_error("Unhandled request type");
}

/**
 * @brief Whether a request must observe the updates accepted before it, under
 * `UPDATE_ON_POLL_OR_READ`.
 */
static constexpr bool
reads_updates(const proto::Request::ClientReqCase proto_case) {
    using ReqCase = proto::Request::ClientReqCase;

    switch (proto_case) {
        case ReqCase::kTableSizeReq:
        case ReqCase::kTableSchemaReq:
        case ReqCase::kTableMakePortReq:
        case ReqCase::kTableRemoveReq:
        case ReqCase::kTableMakeViewReq:
        case ReqCase::kViewDimensionsReq:
        case ReqCase::kViewToColumnsStringReq:
        case ReqCase::kViewToCsvReq:
        case ReqCase::kViewToRowsStringReq:
        case ReqCase::kViewToNdjsonStringReq:
        case ReqCase::kViewToArrowReq:
        case ReqCase::kViewSchemaReq:
        case ReqCase::kViewGetMinMaxReq:
        case ReqCase::kViewOnUpdateReq:
        case ReqCase::kViewCollapseReq:
        case ReqCase::kViewExpandReq:
        case ReqCase::kViewSetDepthReq:
            return true;
        default:
            return false;
    }
}

static std::string_view
view_sides_to_string(const ErasedView& view) {
    switch (view.sides()) {
        case 0:
            return "zero";
        case 1:
            return "one";
        case 2:
            return "two";
        default:
            PSP_COMPLAIN_AND_ABORT("Invalid number of sides");
    }
}

static std::uint32_t
calculate_num_hidden(const ErasedView& view, const t_view_config& config) {
    LOG_DEBUG("Calculating num hidden");
    auto num_hidden = 0;
    auto sides = view.sides();
    LOG_DEBUG("View sides: " << sides);
    switch (sides) {
        case 0:
            break;
        case 1:
        case 2: {
            const auto& cols = config.get_columns();
            for (const auto& s : config.get_sortspec()) {
                LOG_DEBUG("Checking sort spec: " << s.m_colname);
                if (std::find(cols.begin(), cols.end(), s.m_colname)
                    == cols.end()) {
                    LOG_DEBUG("Found hidden column: " << s.m_colname);
                    num_hidden++;
                }
            }
            for (const auto& s : config.get_col_sortspec()) {
                if (std::find(cols.begin(), cols.end(), s.m_colname)
                    == cols.end()) {
                    LOG_DEBUG("Found hidden column: " << s.m_colname);
                    num_hidden++;
                }
            }
        } break;
        default:
            PSP_COMPLAIN_AND_ABORT(
                "Invalid number of sides: " + std::to_string(view.sides())
            );
    }
    return num_hidden;
}

template <typename A>
static t_tscalar
coerce_to(const t_dtype dtype, const A& val) {
    if constexpr (std::is_same_v<A, const char*>) {
        t_tscalar scalar;
        scalar.clear();
        switch (dtype) {
            case DTYPE_STR:
                scalar.set(val);
                return scalar;
            case DTYPE_BOOL:
                scalar.set(val == "true");
                return scalar;
            case DTYPE_FLOAT32:
                scalar.set(std::stof(val));
                return scalar;
            case DTYPE_FLOAT64:
                scalar.set(std::stod(val));
                return scalar;
            case DTYPE_UINT8:
                scalar.set((std::uint8_t)std::stoul(val));
                return scalar;
            case DTYPE_UINT16:
                scalar.set((std::uint16_t)std::stoul(val));
                return scalar;
            case DTYPE_UINT32:
                scalar.set((std::uint32_t)std::stoul(val));
                return scalar;
            case DTYPE_UINT64:
                scalar.set((std::uint64_t)std::stoull(val));
                return scalar;
            case DTYPE_INT8:
                scalar.set((std::int8_t)std::stoi(val));
                return scalar;
            case DTYPE_INT16:
                scalar.set((std::int16_t)std::stoi(val));
                return scalar;
            case DTYPE_INT32:
                scalar.set((std::int32_t)std::stoi(val));
                return scalar;
            case DTYPE_INT64:
                scalar.set((std::int64_t)std::stoll(val));
                return scalar;
            case DTYPE_TIME: {
                std::chrono::system_clock::time_point tp;

                if (!parse_all_date_time(tp, val)) {
                    PSP_COMPLAIN_AND_ABORT("Invalid date format");
                }

                // If parsing succeeded, create a time structure
                t_time time{
                    std::chrono::duration_cast<std::chrono::milliseconds>(
                        tp.time_since_epoch()
                    )
                        .count()
                };

                LOG_DEBUG("Parsed time: " << time.raw_value());
                scalar.set(time);
                return scalar;
            }
            case DTYPE_DATE: {
                std::tm tm = {};
                if (!parse_all_date_time(tm, val)) {
                    PSP_COMPLAIN_AND_ABORT("Invalid date format");
                }
                t_date date{
                    static_cast<std::int16_t>(tm.tm_year + 1900),
                    static_cast<std::int8_t>(tm.tm_mon),
                    static_cast<std::int8_t>(tm.tm_mday)
                };

                LOG_DEBUG("Parsed date: " << date.str());
                scalar.set(date);
                return scalar;
            }
            default:
                PSP_COMPLAIN_AND_ABORT(
                    "Column of type " + dtype_to_str(dtype)
                    + " cannot cast from string"
                );
        }
    } else if constexpr (std::is_same_v<A, double>) {
        t_tscalar scalar;
        scalar.clear();
        switch (dtype) {
            case DTYPE_BOOL:
                scalar.set(val == 1);
                return scalar;
            case DTYPE_UINT8:
            case DTYPE_UINT16:
            case DTYPE_INT8:
            case DTYPE_INT16:
            case DTYPE_INT32:
                scalar.set(static_cast<std::int32_t>(val));
                return scalar;
            case DTYPE_INT64:
            case DTYPE_UINT32:
            case DTYPE_UINT64:
            case DTYPE_FLOAT32:
            case DTYPE_FLOAT64:
                scalar.set(static_cast<double>(val));
                return scalar;
            case DTYPE_DATE: {
                const auto secs = static_cast<std::int64_t>(val / 1000);
                const std::tm tm = gmtime_from_epoch_ms(secs * 1000);
                t_date date{
                    static_cast<std::int16_t>(tm.tm_year + 1900),
                    static_cast<std::int8_t>(tm.tm_mon),
                    static_cast<std::int8_t>(tm.tm_mday)
                };

                scalar.set(date);
                return scalar;
            }
            case DTYPE_TIME: {
                t_time time{std::chrono::milliseconds((long long)val).count()};
                scalar.set(time);
                return scalar;
            }
            default:
                std::stringstream ss;
                ss << "Unsupported double type: " << dtype;
                PSP_COMPLAIN_AND_ABORT(ss.str());
        }
    } else if constexpr (std::is_same_v<A, std::int32_t>) {
        return t_tscalar(val);
    } else if constexpr (std::is_same_v<A, std::int64_t>) {
        return t_tscalar(val);
    } else if constexpr (std::is_same_v<A, bool>) {
        return t_tscalar(val);
    } else {
        static_assert(!std::is_same_v<A, A>, "Unsupported type");
    }
}

ProtoServer::BuiltViewConfig
ProtoServer::build_view_config(
    const std::shared_ptr<Table>& table, const proto::ViewConfig& cfg
) {
    auto schema =
        std::make_shared<t_schema>(table->get_gnode()->get_output_schema());

    const auto& group_by = cfg.group_by();
    std::vector<std::string> row_pivots{
        group_by.begin(), group_by.end()
    };

    const auto& split_by = cfg.split_by();
    std::vector<std::string> column_pivots{
        split_by.begin(), split_by.end()
    };

    const auto& aggs = cfg.aggregates();
    tsl::ordered_map<std::string, std::vector<std::string>> aggregates;
    for (const auto& [col_name, agg_list] : aggs) {
        aggregates[col_name] = std::vector<std::string>();
        for (const auto& agg : agg_list.aggregations()) {
            aggregates[col_name].push_back(agg);
        }
    }

    const auto& sorts = cfg.sort();
    std::vector<t_sortspec> sortby;
    std::vector<std::vector<std::string>> sort_str;
    for (const auto& sort : sorts) {
        const char* column_sort = sort_op_str_from_proto(sort.op());
        sort_str.push_back({sort.column(), column_sort});
    }

    bool column_only = false;
    bool is_total =
        cfg.has_group_rollup_mode() ? cfg.group_rollup_mode() == 2 : false;

    // make sure that primary keys are created for column-only views
    if (row_pivots.empty() && !column_pivots.empty()) {
        row_pivots.emplace_back("psp_okey");
        column_only = true;
    }

    std::vector<std::shared_ptr<t_computed_expression>> expressions;
    auto exprs = parse_expression_strings(cfg.expressions());

    std::vector<std::tuple<
        std::string,
        std::string,
        std::string,
        std::vector<std::pair<std::string, std::string>>>>
        legacy_exprs;

    legacy_exprs.resize(1);
    for (const auto& expr : exprs) {
        legacy_exprs[0] = {
            expr.expression_alias,
            expr.expression,
            expr.parse_expression_string,
            std::vector<std::pair<std::string, std::string>>{
                expr.column_id_map.begin(), expr.column_id_map.end()
            }
        };

        // Validate these expression, creating is not the same thing!
        const auto& res = table->validate_expressions(legacy_exprs);
        if (!res.get_expression_errors().empty()) {
            // TODO unify error reporting - this works differently than
            // `validate_expressions()`. In this case there is
            // guaranteed to only be one ...
            PSP_COMPLAIN_AND_ABORT(res.get_expression_errors()
                                       .at(expr.expression_alias)
                                       .m_error_message);
        }

        const auto& gnode = table->get_gnode();
        auto column_id_map =
            std::vector<std::pair<std::string, std::string>>(
                expr.column_id_map.begin(), expr.column_id_map.end()
            );

        auto expr_vocab = gnode->get_expression_vocab();
        t_expression_vocab& expression_vocab = *expr_vocab;
        auto expression_regex_mapping =
            gnode->get_expression_regex_mapping();
        t_regex_mapping& regex_mapping = *expression_regex_mapping;

        std::shared_ptr<t_computed_expression> computed_expression =
            table->get_computed_expression_parser().precompute(
                expr.expression_alias,
                expr.expression,
                expr.parse_expression_string,
                column_id_map,
                gnode->get_table_sptr(),
                gnode->get_pkey_map(),
                schema,
                expression_vocab,
                regex_mapping
            );

        auto dtype = computed_expression->get_dtype();

        schema->add_column(expr.expression_alias, dtype);
        expressions.push_back(std::make_shared<t_computed_expression>(
            expr.expression_alias,
            expr.expression,
            expr.parse_expression_string,
            column_id_map,
            dtype
        ));
    }

    std::vector<t_window_spec> windows;
    windows.reserve(cfg.windows_size());
    const t_schema& table_schema = table->get_schema();

    // `windows` is a proto map keyed by output alias; iterate in
    // sorted-name order so output column registration (and thus
    // any error precedence) is deterministic.
    std::vector<std::string> window_names;
    window_names.reserve(cfg.windows_size());
    for (const auto& it : cfg.windows()) {
        window_names.push_back(it.first);
    }
    std::sort(window_names.begin(), window_names.end());
    for (const auto& name : window_names) {
        const auto& w = cfg.windows().at(name);
        if (name.empty()) {
            PSP_COMPLAIN_AND_ABORT("Window `name` must not be empty");
        }

        if (schema->has_column(name)) {
            PSP_COMPLAIN_AND_ABORT(
                "Window `name` collides with an existing column: "
                + name
            );
        }

        if (!schema->has_column(w.source())) {
            PSP_COMPLAIN_AND_ABORT(
                "Window `source` column not found: " + w.source()
            );
        }

        // `order_by`/`partition_by` must be real `Table` columns -
        // the window engine reads them from the gnode master table,
        // where expression aliases do not exist. An OMITTED
        // `order_by` takes natural (primary key) order.
        if (w.has_order_by()
            && !table_schema.has_column(w.order_by().column())) {
            PSP_COMPLAIN_AND_ABORT(
                "Window `order_by` must be a `Table` column: "
                + w.order_by().column()
            );
        }

        for (const auto& p : w.partition_by()) {
            if (!table_schema.has_column(p)) {
                PSP_COMPLAIN_AND_ABORT(
                    "Window `partition_by` must be a `Table` column: "
                    + p
                );
            }
        }

        static const std::unordered_map<std::string, t_window_op>
            WINDOW_OPS{
                {"sum", t_window_op::WINDOW_OP_SUM},
                {"avg", t_window_op::WINDOW_OP_AVG},
                {"count", t_window_op::WINDOW_OP_COUNT},
                {"min", t_window_op::WINDOW_OP_MIN},
                {"max", t_window_op::WINDOW_OP_MAX},
                {"stddev", t_window_op::WINDOW_OP_STDDEV},
                {"var", t_window_op::WINDOW_OP_VAR},
                {"first", t_window_op::WINDOW_OP_FIRST},
                {"last", t_window_op::WINDOW_OP_LAST},
                {"lag", t_window_op::WINDOW_OP_LAG},
                {"lead", t_window_op::WINDOW_OP_LEAD},
                {"diff", t_window_op::WINDOW_OP_DIFF},
                {"rate", t_window_op::WINDOW_OP_RATE},
                {"ema", t_window_op::WINDOW_OP_EMA},
                {"row_number", t_window_op::WINDOW_OP_ROW_NUMBER},
            };

        const auto op_entry = WINDOW_OPS.find(w.op());
        if (op_entry == WINDOW_OPS.end()) {
            PSP_COMPLAIN_AND_ABORT(
                "Window `op` not implemented in this build: " + w.op()
            );
        }

        t_window_op op = op_entry->second;

        // An OMITTED frame means cumulative for aggregating
        // ops - the initializer below IS that default.
        t_window_frame_type frame_type =
            t_window_frame_type::WINDOW_FRAME_CUMULATIVE;
        t_uindex frame_rows = 0;
        double frame_range = 0;
        bool has_frame = true;
        switch (w.frame_case()) {
            case proto::WindowSpec::kRows:
                frame_type = t_window_frame_type::WINDOW_FRAME_ROWS;
                frame_rows = w.rows();
                break;
            case proto::WindowSpec::kCumulative:
                frame_type =
                    t_window_frame_type::WINDOW_FRAME_CUMULATIVE;
                break;
            case proto::WindowSpec::kRange: {
                frame_type = t_window_frame_type::WINDOW_FRAME_RANGE;
                frame_range = w.range();
                if (!(frame_range > 0)) {
                    PSP_COMPLAIN_AND_ABORT(
                        "Window `range` must be a positive interval"
                    );
                }

                // Interval arithmetic is defined on the order
                // column's raw units (ms for datetime, days for
                // date) - the natural-order fallback has no units,
                // so `range` requires an explicit `order_by`.
                if (!w.has_order_by()) {
                    PSP_COMPLAIN_AND_ABORT(
                        "Window `range` frames require an explicit "
                        "`order_by`"
                    );
                }

                t_dtype order_dtype =
                    table_schema.get_dtype(w.order_by().column());
                switch (order_dtype) {
                    case DTYPE_INT8:
                    case DTYPE_INT16:
                    case DTYPE_INT32:
                    case DTYPE_INT64:
                    case DTYPE_UINT8:
                    case DTYPE_UINT16:
                    case DTYPE_UINT32:
                    case DTYPE_UINT64:
                    case DTYPE_FLOAT32:
                    case DTYPE_FLOAT64:
                    case DTYPE_TIME:
                    case DTYPE_DATE:
                        break;
                    default:
                        PSP_COMPLAIN_AND_ABORT(
                            "Window `range` frames require a numeric "
                            "or temporal `order_by` column: "
                            + w.order_by().column()
                        );
                }
            } break;
            default:
                has_frame = false;
                break;
        }

        switch (op) {
            case t_window_op::WINDOW_OP_LAG:
            case t_window_op::WINDOW_OP_LEAD:
            case t_window_op::WINDOW_OP_DIFF:
                if (has_frame) {
                    PSP_COMPLAIN_AND_ABORT(
                        "Window `frame` is not applicable to "
                        "`lag`/`lead`/`diff` (use `offset`)"
                    );
                }
                break;
            case t_window_op::WINDOW_OP_RATE:
                if (frame_type
                        != t_window_frame_type::WINDOW_FRAME_RANGE
                    || !has_frame) {
                    PSP_COMPLAIN_AND_ABORT(
                        "Window `rate` requires a `range` frame"
                    );
                }
                break;
            case t_window_op::WINDOW_OP_EMA:
                if (has_frame
                    && frame_type
                        != t_window_frame_type::
                            WINDOW_FRAME_CUMULATIVE) {
                    PSP_COMPLAIN_AND_ABORT(
                        "Window `ema` is cumulative; it does not "
                        "accept a `rows` or `range` frame"
                    );
                }

                if (!w.has_alpha() || !(w.alpha() > 0)
                    || w.alpha() > 1) {
                    PSP_COMPLAIN_AND_ABORT(
                        "Window `ema` requires `alpha` in (0, 1]"
                    );
                }
                break;
            case t_window_op::WINDOW_OP_ROW_NUMBER:
                if (has_frame
                    && frame_type
                        != t_window_frame_type::
                            WINDOW_FRAME_CUMULATIVE) {
                    PSP_COMPLAIN_AND_ABORT(
                        "Window `row_number` is positional; it does "
                        "not accept a `rows` or `range` frame"
                    );
                }
                break;
            default:
                break;
        }

        if (!t_window_engine::is_implemented(op, frame_type)) {
            PSP_COMPLAIN_AND_ABORT(
                "Window op/frame combination not implemented"
            );
        }

        t_dtype source_dtype = schema->get_dtype(w.source());
        t_dtype dtype =
            t_window_engine::resolve_dtype(op, source_dtype);
        if (dtype == DTYPE_NONE) {
            PSP_COMPLAIN_AND_ABORT(
                "Window op requires a numeric `source` column: "
                + w.source()
            );
        }

        t_window_spec spec;
        spec.m_name = name;
        spec.m_source = w.source();

        // Empty `m_order_by` = natural (primary key) order; the
        // engine's comparator degenerates to its pkey tiebreak when
        // every order key is absent.
        spec.m_order_by =
            w.has_order_by() ? w.order_by().column() : "";
        spec.m_order_desc =
            w.has_order_by() && w.order_by().desc();
        spec.m_partition_by = {
            w.partition_by().begin(), w.partition_by().end()
        };
        spec.m_op = op;
        spec.m_frame_type = frame_type;
        spec.m_frame_rows = frame_rows;
        spec.m_frame_range = frame_range;
        spec.m_offset = w.has_offset() ? w.offset() : 1;
        spec.m_alpha = w.has_alpha() ? w.alpha() : 0;
        spec.m_dtype = dtype;

        schema->add_column(spec.m_name, dtype);
        windows.push_back(std::move(spec));
    }

    t_vocab vocab;
    vocab.init(false);
    std::vector<
        std::tuple<std::string, std::string, std::vector<t_tscalar>>>
        filter;
    filter.reserve(cfg.filter().size());

    for (const auto& f : cfg.filter()) {
        for (const auto& arg : f.value()) {
            switch (arg.scalar_case()) {
                case proto::Scalar::kString: {
#ifdef PSP_SSO_SCALAR
                    if (!t_tscalar::can_store_inplace(arg.string())) {
                        vocab.get_interned(arg.string());
                    }
#else
                    vocab.get_interned(arg.string());
#endif
                    break;
                }
                case proto::Scalar::kBool:
                case proto::Scalar::kFloat:
                case proto::Scalar::kNull:
                case proto::Scalar::SCALAR_NOT_SET:
                    break;
            }
        }
    }

    for (const auto& f : cfg.filter()) {
        std::vector<t_tscalar> args;
        args.reserve(f.value().size());
        for (const auto& arg : f.value()) {
            t_tscalar a;
            a.clear();
            switch (arg.scalar_case()) {
                case proto::Scalar::kBool: {
                    a.set(arg.bool_());
                    args.push_back(a);
                    break;
                }
                case proto::Scalar::kFloat: {
                    a = coerce_to(
                        schema->get_dtype(f.column()), arg.float_()
                    );

                    args.push_back(a);
                    break;
                }
                case proto::Scalar::kString: {
                    if (!schema->has_column(f.column())) {
                        PSP_COMPLAIN_AND_ABORT(
                            "Filter column not in schema: " + f.column()
                        );
                    }

#ifdef PSP_SSO_SCALAR
                    if (!t_tscalar::can_store_inplace(arg.string())) {
#endif
                        a = coerce_to(
                            schema->get_dtype(f.column()),
                            vocab.unintern_c(
                                vocab.get_interned(arg.string())
                            )
                        );
#ifdef PSP_SSO_SCALAR
                    } else {

                        a = coerce_to(
                            schema->get_dtype(f.column()),
                            arg.string().c_str()
                        );
                    }
#endif
                    args.push_back(a);
                    break;
                }
                case proto::Scalar::kNull:
                    a.set(t_none());
                    args.push_back(a);
                    break;
                case proto::Scalar::SCALAR_NOT_SET:
                    PSP_COMPLAIN_AND_ABORT(
                        "Filter scalar type not implemented: "
                        + std::to_string(arg.scalar_case())
                    )
                    break;
            }
        }

        filter.emplace_back(f.column(), f.op(), args);
    }

    const auto& cols = cfg.columns();
    std::vector<std::string> columns;
    if (cols.has_columns()) {
        columns = {
            cols.columns().columns().begin(),
            cols.columns().columns().end()
        };
    } else {
        columns = table->get_column_names();
        for (const auto& f : expressions) {
            columns.push_back(f->get_expression_alias());
        }
        for (const auto& w : windows) {
            columns.push_back(w.m_name);
        }
    }

    LOG_DEBUG(
        "Creating view config with \n"
        << "row_pivots: " << row_pivots << '\n'
        << "column_pivots: " << column_pivots
        << '\n'
        // << "aggregates: " << aggregates << '\n'
        << "columns: " << columns
        << '\n'
        // << "filter: " << filter << '\n'
        << "sort_str: " << sort_str << '\n'
        << "expressions: " << expressions << '\n'
        << "column_only: " << column_only << '\n'
    );

    std::string filter_op;
    switch (cfg.filter_op()) {
        case proto::ViewConfig_FilterReducer::
            ViewConfig_FilterReducer_OR:
            filter_op = "or";
            break;
        case proto::ViewConfig_FilterReducer::
            ViewConfig_FilterReducer_AND:
        default:
            filter_op = "and";
            break;
    }

    LOG_DEBUG("FILTER_OP: " << filter_op);

    bool leaves_only =
        cfg.has_group_rollup_mode() ? cfg.group_rollup_mode() == 1 : false;
    bool total_only =
        cfg.has_group_rollup_mode() ? cfg.group_rollup_mode() == 2 : false;
    bool split_rollup = cfg.has_split_rollup_mode()
        && cfg.split_rollup_mode()
            == proto::SplitRollupMode::SPLIT_ROLLUP_MODE_ROLLUP;

    auto config = std::make_shared<t_view_config>(
        vocab,
        row_pivots,
        column_pivots,
        aggregates,
        columns,
        filter,
        sort_str,
        expressions,
        filter_op,
        column_only,
        leaves_only,
        total_only,
        windows,
        split_rollup
    );
    config->init(schema);

    if (cfg.has_group_by_depth()) {
        config->set_row_pivot_depth(cfg.group_by_depth());
    }

    std::uint32_t sides;

    if (!group_by.empty() || !split_by.empty()) {
        if (!split_by.empty()) {
            sides = 2;
        } else {
            sides = 1;
        }
    } else if (total_only) {
        sides = 1;
    } else {
        sides = 0;
    }

    bool is_unit_context = !table->is_derived()
        && table->get_index().empty() && sides == 0
        && row_pivots.empty() && column_pivots.empty()
        && aggregates.empty() && columns.empty() && sort_str.empty()
        && cfg.expressions().empty() && cfg.windows().empty();

    return BuiltViewConfig{schema, config, sides, is_unit_context};
}

void
ProtoServer::_handle_registry_request(
    std::uint32_t client_id, const Request& req, t_outbox& out
) {
    auto push_resp = [&](Response&& resp) {
        resp.set_msg_id(req.msg_id());
        resp.set_entity_id(req.entity_id());
        out.emit(client_id, resp);
    };

    switch (req.client_req_case()) {
        case proto::Request::kGetFeaturesReq: {
            proto::Response resp;
            const auto& features = resp.mutable_get_features_resp();
            features->set_group_by(true);
            features->set_split_by(true);
            features->set_sort(true);
            features->set_on_update(true);
            features->set_expressions(true);
            features->set_view_derivations(true);
            features->set_expand_collapse(true);
            features->set_update(true);
            features->set_metadata(true);

            const auto window_agg = [](const char* name,
                                        std::initializer_list<const char*> frames,
                                        bool offset,
                                        bool alpha,
                                        std::optional<proto::ColumnType> result_type
                                     ) {
                proto::WindowAggregateArgs args;
                args.set_name(name);
                for (const auto* frame : frames) {
                    args.add_frames(frame);
                }
                args.set_offset(offset);
                args.set_alpha(alpha);
                if (result_type.has_value()) {
                    args.set_result_type(*result_type);
                }
                return args;
            };

            const std::initializer_list<const char*> frames{
                "rows", "range", "cumulative"
            };
            const std::initializer_list<const char*> no_frames{};

            proto::GetFeaturesResp_WindowAggregateOptions numeric_aggs;
            *numeric_aggs.add_options() =
                window_agg("sum", frames, false, false, proto::ColumnType::FLOAT);
            *numeric_aggs.add_options() =
                window_agg("avg", frames, false, false, proto::ColumnType::FLOAT);
            *numeric_aggs.add_options() =
                window_agg("count", frames, false, false, proto::ColumnType::INTEGER);
            *numeric_aggs.add_options() =
                window_agg("min", frames, false, false, std::nullopt);
            *numeric_aggs.add_options() =
                window_agg("max", frames, false, false, std::nullopt);
            *numeric_aggs.add_options() =
                window_agg("stddev", frames, false, false, proto::ColumnType::FLOAT);
            *numeric_aggs.add_options() =
                window_agg("var", frames, false, false, proto::ColumnType::FLOAT);
            *numeric_aggs.add_options() =
                window_agg("lag", no_frames, true, false, std::nullopt);
            *numeric_aggs.add_options() =
                window_agg("lead", no_frames, true, false, std::nullopt);
            *numeric_aggs.add_options() =
                window_agg("diff", no_frames, true, false, proto::ColumnType::FLOAT);
            // `rate` is defined on the order key's units, so only a `range`
            // frame is meaningful for it.
            *numeric_aggs.add_options() =
                window_agg("rate", {"range"}, false, false, proto::ColumnType::FLOAT);
            // `ema` is recursive - a smoothing factor, never a frame.
            *numeric_aggs.add_options() =
                window_agg("ema", no_frames, false, true, proto::ColumnType::FLOAT);
            *numeric_aggs.add_options() = window_agg(
                "row_number", no_frames, false, false, proto::ColumnType::INTEGER
            );

            proto::GetFeaturesResp_WindowAggregateOptions any_aggs;
            *any_aggs.add_options() =
                window_agg("count", frames, false, false, proto::ColumnType::INTEGER);
            *any_aggs.add_options() =
                window_agg("min", frames, false, false, std::nullopt);
            *any_aggs.add_options() =
                window_agg("max", frames, false, false, std::nullopt);
            *any_aggs.add_options() =
                window_agg("lag", no_frames, true, false, std::nullopt);
            *any_aggs.add_options() =
                window_agg("lead", no_frames, true, false, std::nullopt);
            *any_aggs.add_options() = window_agg(
                "row_number", no_frames, false, false, proto::ColumnType::INTEGER
            );

            auto& window_aggs = *features->mutable_window_aggregates();
            window_aggs[proto::ColumnType::INTEGER] = numeric_aggs;
            window_aggs[proto::ColumnType::FLOAT] = std::move(numeric_aggs);
            window_aggs[proto::ColumnType::STRING] = any_aggs;
            window_aggs[proto::ColumnType::DATE] = any_aggs;
            window_aggs[proto::ColumnType::DATETIME] = any_aggs;
            window_aggs[proto::ColumnType::BOOLEAN] = std::move(any_aggs);

            features->add_group_rollup_mode(proto::GroupRollupMode::ROLLUP);
            features->add_group_rollup_mode(proto::GroupRollupMode::FLAT);
            features->add_group_rollup_mode(proto::GroupRollupMode::TOTAL);
            features->add_split_rollup_mode(
                proto::SplitRollupMode::SPLIT_ROLLUP_MODE_FLAT
            );
            features->add_split_rollup_mode(
                proto::SplitRollupMode::SPLIT_ROLLUP_MODE_ROLLUP
            );
            proto::GetFeaturesResp_ColumnTypeOptions opts;
            opts.add_options("==");
            opts.add_options("!=");
            opts.add_options(">");
            opts.add_options(">=");
            opts.add_options("<");
            opts.add_options("<=");
            opts.add_options("begins with");
            opts.add_options("not begins with");
            opts.add_options("contains");
            opts.add_options("not contains");
            opts.add_options("ends with");
            opts.add_options("not ends with");
            opts.add_options("matches");
            opts.add_options("not matches");
            opts.add_options("in");
            opts.add_options("not in");
            opts.add_options("is not null");
            opts.add_options("is null");
            (*features->mutable_filter_ops())[proto::ColumnType::STRING] =
                std::move(opts);

            proto::GetFeaturesResp_ColumnTypeOptions opts2;
            opts2.add_options("==");
            opts2.add_options("!=");
            opts2.add_options(">");
            opts2.add_options(">=");
            opts2.add_options("<");
            opts2.add_options("<=");
            opts2.add_options("is not null");
            opts2.add_options("is null");
            (*features->mutable_filter_ops())[proto::ColumnType::INTEGER] =
                opts2;
            (*features->mutable_filter_ops())[proto::ColumnType::FLOAT] = opts2;
            (*features->mutable_filter_ops())[proto::ColumnType::DATE] = opts2;
            (*features->mutable_filter_ops())[proto::ColumnType::DATETIME] =
                opts2;
            (*features->mutable_filter_ops())[proto::ColumnType::INTEGER] =
                std::move(opts2);

            proto::GetFeaturesResp_ColumnTypeOptions opts3;
            opts3.add_options("==");
            // opts3.add_options("!=");
            opts.add_options("is not null");
            opts.add_options("is null");
            (*features->mutable_filter_ops())[proto::ColumnType::BOOLEAN] =
                opts2;

            const auto add_extrema_by =
                [](proto::GetFeaturesResp_AggregateOptions& opts) {
                    for (const auto by_type :
                         {proto::ColumnType::FLOAT,
                          proto::ColumnType::DATE,
                          proto::ColumnType::DATETIME}) {
                        for (const auto* name : {"min by", "max by"}) {
                            auto* agg = opts.add_aggregates();
                            agg->set_name(name);
                            agg->add_args(by_type);
                        }
                    }
                };

            proto::GetFeaturesResp_AggregateOptions string_opts;
            string_opts.add_aggregates()->set_name("count");
            string_opts.add_aggregates()->set_name("any");
            string_opts.add_aggregates()->set_name("distinct count");
            string_opts.add_aggregates()->set_name("distinct leaf");
            string_opts.add_aggregates()->set_name("dominant");
            string_opts.add_aggregates()->set_name("first");
            string_opts.add_aggregates()->set_name("join");
            string_opts.add_aggregates()->set_name("last");
            string_opts.add_aggregates()->set_name("last by index");
            string_opts.add_aggregates()->set_name("median");
            string_opts.add_aggregates()->set_name("q1");
            string_opts.add_aggregates()->set_name("q3");
            string_opts.add_aggregates()->set_name("unique");
            add_extrema_by(string_opts);
            (*features->mutable_aggregates())[proto::ColumnType::STRING] =
                string_opts;

            proto::GetFeaturesResp_AggregateOptions bool_opts;
            bool_opts.add_aggregates()->set_name("count");
            bool_opts.add_aggregates()->set_name("and");
            bool_opts.add_aggregates()->set_name("any");
            bool_opts.add_aggregates()->set_name("distinct count");
            bool_opts.add_aggregates()->set_name("distinct leaf");
            bool_opts.add_aggregates()->set_name("dominant");
            bool_opts.add_aggregates()->set_name("first");
            bool_opts.add_aggregates()->set_name("last");
            bool_opts.add_aggregates()->set_name("last by index");
            bool_opts.add_aggregates()->set_name("or");
            bool_opts.add_aggregates()->set_name("unique");
            (*features->mutable_aggregates())[proto::ColumnType::BOOLEAN] =
                bool_opts;

            proto::GetFeaturesResp_AggregateOptions number_opts;
            number_opts.add_aggregates()->set_name("sum");
            number_opts.add_aggregates()->set_name("abs sum");
            number_opts.add_aggregates()->set_name("any");
            number_opts.add_aggregates()->set_name("avg");
            number_opts.add_aggregates()->set_name("count");
            number_opts.add_aggregates()->set_name("distinct count");
            number_opts.add_aggregates()->set_name("distinct leaf");
            number_opts.add_aggregates()->set_name("dominant");
            number_opts.add_aggregates()->set_name("first");
            number_opts.add_aggregates()->set_name("gmv");
            number_opts.add_aggregates()->set_name("high");
            number_opts.add_aggregates()->set_name("low");
            number_opts.add_aggregates()->set_name("max");
            number_opts.add_aggregates()->set_name("min");
            number_opts.add_aggregates()->set_name("high minus low");
            number_opts.add_aggregates()->set_name("last by index");
            number_opts.add_aggregates()->set_name("last minus first");
            number_opts.add_aggregates()->set_name("last");
            number_opts.add_aggregates()->set_name("mean");
            number_opts.add_aggregates()->set_name("median");
            number_opts.add_aggregates()->set_name("mul");
            number_opts.add_aggregates()->set_name("q1");
            number_opts.add_aggregates()->set_name("q3");
            number_opts.add_aggregates()->set_name("pct sum parent");
            number_opts.add_aggregates()->set_name("pct sum total");
            number_opts.add_aggregates()->set_name("stddev");
            number_opts.add_aggregates()->set_name("sum abs");
            number_opts.add_aggregates()->set_name("sum or zero");
            number_opts.add_aggregates()->set_name("unique");
            number_opts.add_aggregates()->set_name("var");
            auto args3 = number_opts.add_aggregates();
            args3->set_name("weighted mean");
            args3->add_args(proto::ColumnType::FLOAT);
            add_extrema_by(number_opts);
            (*features->mutable_aggregates())[proto::ColumnType::INTEGER] =
                number_opts;

            (*features->mutable_aggregates())[proto::ColumnType::FLOAT] =
                number_opts;

            proto::GetFeaturesResp_AggregateOptions datetime_opts;
            datetime_opts.add_aggregates()->set_name("count");
            datetime_opts.add_aggregates()->set_name("any");
            datetime_opts.add_aggregates()->set_name("avg");
            datetime_opts.add_aggregates()->set_name("distinct count");
            datetime_opts.add_aggregates()->set_name("distinct leaf");
            datetime_opts.add_aggregates()->set_name("dominant");
            datetime_opts.add_aggregates()->set_name("first");
            datetime_opts.add_aggregates()->set_name("high");
            datetime_opts.add_aggregates()->set_name("low");
            datetime_opts.add_aggregates()->set_name("min");
            datetime_opts.add_aggregates()->set_name("max");
            datetime_opts.add_aggregates()->set_name("last by index");
            datetime_opts.add_aggregates()->set_name("last");
            datetime_opts.add_aggregates()->set_name("median");
            datetime_opts.add_aggregates()->set_name("q1");
            datetime_opts.add_aggregates()->set_name("q3");
            datetime_opts.add_aggregates()->set_name("unique");
            (*features->mutable_aggregates())[proto::ColumnType::DATE] =
                datetime_opts;

            (*features->mutable_aggregates())[proto::ColumnType::DATETIME] =
                datetime_opts;

            features->MergeFrom(m_identity);
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kGetHostedTablesReq: {
            const auto& r = req.get_hosted_tables_req();
            if (!r.subscribe()) {
                proto::Response resp;
                const auto resources = m_resources.read();
                resources->fill_hosted_tables(
                    resp.mutable_get_hosted_tables_resp(), r.metadata()
                );

                push_resp(std::move(resp));
            } else {
                Subscription sub_info;
                sub_info.id = req.msg_id();
                sub_info.client_id = client_id;
                sub_info.metadata = r.metadata();
                m_resources.write()->create_on_hosted_tables_update_sub(sub_info
                );
            }

            break;
        }
        case proto::Request::kRemoveHostedTablesUpdateReq: {
            auto sub_id = req.remove_hosted_tables_update_req().id();
            m_resources.write()->remove_on_hosted_tables_update_sub(
                sub_id, client_id
            );
            proto::Response resp;
            resp.mutable_remove_hosted_tables_update_resp();
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kServerSystemInfoReq: {
            proto::Response resp;
            auto* sys_info = resp.mutable_server_system_info_resp();
#if defined(PSP_ENABLE_WASM) && !defined(PSP_ENABLE_PYTHON)
            const auto heap_size = psp_heap_size();
            sys_info->set_heap_size(heap_size);
            const auto res = mallinfo();
            sys_info->set_used_size(*reinterpret_cast<const unsigned int*>(&res.uordblks));
#elif defined(__linux__) && !defined(PSP_ENABLE_WASM)
#if (__GLIBC__ > 2) || (__GLIBC__ == 2 && __GLIBC_MINOR__ >= 33)
            const auto res = mallinfo2();
            sys_info->set_heap_size(res.arena);
            sys_info->set_used_size(res.uordblks);
#else
            static const auto mallinfo2 = [](){ 
                    struct mallinfo2 {
                        size_t arena;     /* Non-mmapped space allocated (bytes) */
                        size_t ordblks;   /* Number of free chunks */
                        size_t smblks;    /* Number of free fastbin blocks */
                        size_t hblks;     /* Number of mmapped regions */
                        size_t hblkhd;    /* Space allocated in mmapped regions
                                                (bytes) */
                        size_t usmblks;   /* See below */
                        size_t fsmblks;   /* Space in freed fastbin blocks (bytes) */
                        size_t uordblks;  /* Total allocated space (bytes) */
                        size_t fordblks;  /* Total free space (bytes) */
                        size_t keepcost;  /* Top-most, releasable space (bytes) */
                    };            
#ifdef _GNU_SOURCE    
                    return (mallinfo2(*)())dlsym(RTLD_DEFAULT, "mallinfo2");
#else
                    return nullptr;
#endif
                }();
            if (mallinfo2) {
                const auto res = mallinfo2();
                sys_info->set_heap_size(res.arena);
                sys_info->set_used_size(res.uordblks);
            } else { // Fallback to mallinfo if mallinfo2 is not available
                const auto res = mallinfo();
                sys_info->set_heap_size(*reinterpret_cast<const unsigned int*>(&res.arena));
                sys_info->set_used_size(*reinterpret_cast<const unsigned int*>(&res.uordblks));
            }
#endif
#elif defined(__APPLE__) && !defined(PSP_ENABLE_WASM)
            rusage out;
            getrusage(RUSAGE_SELF, &out);
            sys_info->set_heap_size(out.ru_maxrss);
#endif
            sys_info->set_cpu_time(m_cpu_time);
            sys_info->set_cpu_time_epoch(
                std::chrono::duration_cast<std::chrono::milliseconds>(
                    std::chrono::high_resolution_clock::now()
                    - m_cpu_time_start.load()
                )
                    .count()
            );

            m_cpu_time_start = std::chrono::high_resolution_clock::now();
            m_cpu_time = 0;
            push_resp(std::move(resp));
            break;
        }
        default:
            throw std::runtime_error("Unhandled request type");
    }
}

void
ProtoServer::_handle_read_request(
    const t_read_guard& guard,
    std::uint32_t client_id,
    const Request& req,
    t_outbox& out
) {
    auto push_resp = [&](Response&& resp) {
        resp.set_msg_id(req.msg_id());
        resp.set_entity_id(req.entity_id());
        out.emit(client_id, resp);
    };

    switch (req.client_req_case()) {
        case proto::Request::kTableSizeReq: {
            auto table = m_resources.read()->get_table(guard, req.entity_id());
            proto::Response resp;
            auto* tbl_size = resp.mutable_table_size_resp();
            tbl_size->set_size(table->size());
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kTableSchemaReq: {
            auto table = m_resources.read()->get_table(guard, req.entity_id());

            proto::Response resp;
            auto* output_schema =
                resp.mutable_table_schema_resp()->mutable_schema();
            auto table_schema = table->get_schema();
            auto columns = table_schema.columns();
            auto types = table_schema.types();
            for (std::size_t i = 0; i < table_schema.size(); ++i) {
                auto* ktp = output_schema->add_schema();
                ktp->set_name(columns[i]);
                ktp->set_type(dtype_to_column_type(types[i]));
            }

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewSchemaReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            proto::Response resp;
            auto* view_schema =
                resp.mutable_view_schema_resp()->mutable_schema();
            auto schema = view->schema();
            for (const auto& [k, v] : schema) {
                (*view_schema)[k] = dtype_to_column_type(str_to_dtype(v));
            }

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewDimensionsReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            auto table =
                m_resources.read()->get_table_for_view(guard, req.entity_id());

            proto::Response resp;
            auto* view_dims = resp.mutable_view_dimensions_resp();
            auto ncols = view->num_columns();
            auto config = view->get_view_config();
            auto num_hidden = calculate_num_hidden(*view, *config);

            auto num_view_columns = 0;
            const auto real_size = config->get_columns().size();
            if (view->sides() == 2) {
                // ctx2's `num_columns()` already excludes hidden sort
                // columns (option B): visible-only is the value we want
                // to report.
                num_view_columns = ncols;
            } else if (ncols > 0 && real_size > 0) {
                num_view_columns = ncols
                    - (ncols / (config->get_columns().size() + num_hidden))
                        * num_hidden;
            }

            view_dims->set_num_view_columns(num_view_columns);
            view_dims->set_num_view_rows(view->num_rows());
            view_dims->set_num_table_columns(table->get_schema().size());
            view_dims->set_num_table_rows(table->size());

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewGetConfigReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            auto view_config = view->get_view_config();

            proto::Response resp;
            auto* view_config_proto =
                resp.mutable_view_get_config_resp()->mutable_config();

            for (const auto& col : view_config->get_columns()) {
                view_config_proto->mutable_columns()
                    ->mutable_columns()
                    ->add_columns(col);
            }

            if (!view_config->get_row_pivots().empty()) {
                for (const auto& aggspec : view_config->get_aggspecs()) {
                    auto* proto_exprs = view_config_proto->mutable_aggregates();
                    const auto agg = aggspec;
                    if (aggspec.agg() == AGGTYPE_WEIGHTED_MEAN
                        || aggspec.agg() == AGGTYPE_MAX_BY
                        || aggspec.agg() == AGGTYPE_MIN_BY) {

                        proto::ViewConfig_AggList agglist;
                        agglist.add_aggregations(agg.agg_str());
                        agglist.add_aggregations(
                            view_config->aggregate_argument(aggspec)
                        );
                        (*proto_exprs)[aggspec.name()] = agglist;
                    } else {
                        proto::ViewConfig_AggList agglist;
                        agglist.add_aggregations(agg.agg_str());
                        (*proto_exprs)[aggspec.name()] = agglist;
                    }
                }
            }

            for (const auto& agg : view_config->get_row_pivots()) {
                if (agg == "psp_pkey" || agg == "psp_okey") {
                    continue;
                }
                view_config_proto->add_group_by(agg);
            }

            for (const auto& agg : view_config->get_column_pivots()) {
                view_config_proto->add_split_by(agg);
            }

            // TODO: Sort, Expressions, and Aggregations

            for (const auto& sort : view_config->get_sortspec()) {
                auto* proto_sort = view_config_proto->mutable_sort();
                auto* s = proto_sort->Add();
                s->set_column(sort.m_colname);
                s->set_op(sort_op_to_proto(sort.m_sort_type));
            }

            for (const auto& filter : view_config->get_fterm()) {
                auto* proto_filter = view_config_proto->mutable_filter();
                auto* f = proto_filter->Add();
                f->set_column(filter.m_colname);
                f->set_op(filter_op_to_str(filter.m_op));
                auto vals = std::vector<t_tscalar>(filter.m_bag.size());
                if (filter.m_op != FILTER_OP_NOT_IN
                    && filter.m_op != FILTER_OP_IN) {
                    vals.push_back(filter.m_threshold);
                } else {
                    for (const auto& scalar : filter.m_bag) {
                        vals.push_back(scalar);
                    }
                }

                for (const auto& scalar : vals) {
                    auto* s = f->mutable_value()->Add();
                    switch (scalar.get_dtype()) {
                        case DTYPE_BOOL:
                            s->set_bool_(scalar.get<bool>());
                            break;
                        case DTYPE_FLOAT32:
                            s->set_float_(scalar.get<float>());
                            break;
                        case DTYPE_FLOAT64:
                            s->set_float_(scalar.get<double>());
                            break;
                        case DTYPE_INT8:
                            s->set_float_((double)scalar.get<std::int8_t>());
                            break;
                        case DTYPE_INT16:
                            s->set_float_((double)scalar.get<std::int16_t>());
                            break;
                        case DTYPE_INT32:
                            s->set_float_((double)scalar.get<std::int32_t>());
                            break;
                        case DTYPE_INT64:
                            s->set_float_((double)scalar.get<std::int64_t>());
                            break;
                        case DTYPE_UINT8:
                            s->set_float_((double)scalar.get<std::uint8_t>());
                            break;
                        case DTYPE_UINT16:
                            s->set_float_((double)scalar.get<std::uint16_t>());
                            break;
                        case DTYPE_UINT32:
                            s->set_float_((double)scalar.get<std::uint32_t>());
                            break;
                        case DTYPE_UINT64:
                            s->set_float_((double)scalar.get<std::uint64_t>());
                            break;
                        case DTYPE_STR:
                            s->set_string(scalar.get<const char*>());
                            break;
                        case DTYPE_DATE: {
                            auto tm = scalar.get<t_date>();
                            std::stringstream ss;
                            ss << std::setfill('0') << std::setw(4) << tm.year()
                               << "-" << std::setfill('0')
                               << std::setw(2)
                               // Increment month by 1, as date::month is [1-12]
                               // but t_date::month() is [0-11]
                               << tm.month() + 1 << "-" << std::setfill('0')
                               << std::setw(2) << tm.day();
                            s->set_string(ss.str());
                            break;
                        }
                        case DTYPE_TIME:
                            s->set_float_(
                                (double)scalar.get<t_time>().raw_value()
                            );
                            break;
                        case DTYPE_NONE:
                            s->set_null(
                                ::google::protobuf::NullValue::NULL_VALUE
                            );
                            break;
                        default:
                            PSP_COMPLAIN_AND_ABORT(
                                "Invalid scalar type: " + scalar.to_string()
                            );
                    }
                }
            }

            switch (view_config->get_filter_op()) {
                case FILTER_OP_OR:
                    view_config_proto->set_filter_op(
                        proto::ViewConfig_FilterReducer::
                            ViewConfig_FilterReducer_OR
                    );
                    break;
                case FILTER_OP_AND:
                default:
                    view_config_proto->set_filter_op(
                        proto::ViewConfig_FilterReducer::
                            ViewConfig_FilterReducer_AND
                    );
                    break;
            }

            if (view_config->get_row_pivot_depth() != -1) {
                view_config_proto->set_group_by_depth(
                    view_config->get_row_pivot_depth()
                );
            }

            if (view_config->is_total_only()) {
                const auto mode = proto::GroupRollupMode::TOTAL;
                view_config_proto->set_group_rollup_mode(mode);
            } else if (view_config->is_leaves_only()) {
                const auto mode = proto::GroupRollupMode::FLAT;
                view_config_proto->set_group_rollup_mode(mode);
            } else {
                const auto mode = proto::GroupRollupMode::ROLLUP;
                view_config_proto->set_group_rollup_mode(mode);
            }

            view_config_proto->set_split_rollup_mode(
                view_config->is_split_rollup()
                    ? proto::SplitRollupMode::SPLIT_ROLLUP_MODE_ROLLUP
                    : proto::SplitRollupMode::SPLIT_ROLLUP_MODE_FLAT
            );

            for (const auto& expr : view_config->get_expressions()) {
                auto* proto_exprs = view_config_proto->mutable_expressions();
                (*proto_exprs)[expr->get_expression_alias()] =
                    expr->get_expression_string();
            }

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewColumnPathsReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());

            const auto& r = req.view_column_paths_req();
            const auto start_col = r.has_start_col() ? r.start_col() : 0;
            const auto end_col =
                r.has_end_col() ? r.end_col() : view->num_columns();

            proto::Response resp;
            auto* area = resp.mutable_view_column_paths_resp()->mutable_area();

            for (const auto& level : view->column_paths(start_col, end_col)) {
                auto* values = area->Add()->mutable_values();
                values->Reserve(level.size());
                for (const auto& scalar : level) {
                    column_path_scalar_to_proto(scalar, values->Add());
                }
            }

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewToNdjsonStringReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            const auto& r = req.view_to_ndjson_string_req();
            auto config = view->get_view_config();
            std::string nidx{view_sides_to_string(*view)};
            auto num_hidden = calculate_num_hidden(*view, *config);

            auto dims = parse_format_options(
                r.viewport(),
                view->num_columns(),
                view->num_rows(),
                view->sides(),
                config->is_column_only(),
                num_hidden
            );

            auto json_str = view->to_ndjson(
                dims.start_row,
                dims.end_row,
                dims.start_col,
                dims.end_col,
                num_hidden,
                r.formatted(),
                r.index(),
                r.id(),
                view->sides(),
                view->sides() > 0 && !config->is_column_only(),
                nidx,
                config->get_columns().size(),
                view->get_view_config()->get_row_pivots().size()
            );

            proto::Response resp;
            auto* view_cols_str = resp.mutable_view_to_ndjson_string_resp();
            view_cols_str->set_ndjson_string(json_str);
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewToRowsStringReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            const auto& r = req.view_to_rows_string_req();
            auto config = view->get_view_config();
            std::string nidx{view_sides_to_string(*view)};
            auto num_hidden = calculate_num_hidden(*view, *config);

            auto dims = parse_format_options(
                r.viewport(),
                view->num_columns(),
                view->num_rows(),
                view->sides(),
                config->is_column_only(),
                num_hidden
            );

            auto json_str = view->to_rows(
                dims.start_row,
                dims.end_row,
                dims.start_col,
                dims.end_col,
                num_hidden,
                r.formatted(),
                r.index(),
                r.id(),
                view->sides(),
                view->sides() > 0 && !config->is_column_only(),
                nidx,
                config->get_columns().size(),
                view->get_view_config()->get_row_pivots().size()
            );

            proto::Response resp;
            auto* view_cols_str = resp.mutable_view_to_rows_string_resp();
            view_cols_str->set_json_string(json_str);
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewToColumnsStringReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            const auto& r = req.view_to_columns_string_req();
            auto config = view->get_view_config();
            std::string nidx{view_sides_to_string(*view)};
            auto num_hidden = calculate_num_hidden(*view, *config);
            LOG_DEBUG("num_hidden: " << num_hidden);

            auto dims = parse_format_options(
                r.viewport(),
                view->num_columns(),
                view->num_rows(),
                view->sides(),
                config->is_column_only(),
                num_hidden
            );

            auto json_str = view->to_columns(
                dims.start_row,
                dims.end_row,
                dims.start_col,
                dims.end_col,
                num_hidden,
                r.formatted(),
                r.index(),
                r.id(),
                view->sides(),
                view->sides() > 0 && !config->is_column_only() && !config->get_row_pivots().empty(),
                nidx,
                config->get_columns().size(),
                config->get_row_pivots().size()
            );

            proto::Response resp;
            auto* view_cols_str = resp.mutable_view_to_columns_string_resp();
            view_cols_str->set_json_string(json_str);
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewExpressionSchemaReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());

            proto::Response resp;
            auto* view_expr_schema =
                resp.mutable_view_expression_schema_resp()->mutable_schema();
            auto schema = view->expression_schema();
            for (const auto& [k, v] : schema) {
                (*view_expr_schema)[k] = dtype_to_column_type(str_to_dtype(v));
            }

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewToArrowReq: {
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            const auto& r = req.view_to_arrow_req();
            auto config = view->get_view_config();
            auto num_hidden = calculate_num_hidden(*view, *config);
            auto dims = parse_format_options(
                r.viewport(),
                view->num_columns(),
                view->num_rows(),
                view->sides(),
                view->get_view_config()->is_column_only(),
                num_hidden
            );

            proto::Response resp;
            auto* arrow = resp.mutable_view_to_arrow_resp()->mutable_arrow();
            *arrow = *view->to_arrow(
                dims.start_row,
                dims.end_row,
                dims.start_col,
                dims.end_col,
                true,
                parse_arrow_compression(r.compression()),
                r.viewport().machine_column_names()
            );

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewToCsvReq: {
            LOG_DEBUG("Handling ViewToCsvReq");
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            const auto& r = req.view_to_csv_req();
            auto config = view->get_view_config();
            auto num_hidden = calculate_num_hidden(*view, *config);
            auto dims = parse_format_options(
                r.viewport(),
                view->num_columns(),
                view->num_rows(),
                view->sides(),
                view->get_view_config()->is_column_only(),
                num_hidden
            );

            proto::Response resp;
            auto* csv = resp.mutable_view_to_csv_resp()->mutable_csv();
            *csv = *view->to_csv(
                dims.start_row, dims.end_row, dims.start_col, dims.end_col
            );

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewGetMinMaxReq: {
            const auto& col = req.view_get_min_max_req().column_name();
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            const auto min_max = view->get_min_max(col);
            proto::Response resp;
            auto* pair = resp.mutable_view_get_min_max_resp();
            tscalar_to_proto(min_max.first, pair->mutable_min());
            tscalar_to_proto(min_max.second, pair->mutable_max());
            push_resp(std::move(resp));
            break;
        }
        default:
            throw std::runtime_error("Unhandled request type");
    }
}

void
ProtoServer::_handle_write_request(
    const t_write_guard& guard,
    std::uint32_t client_id,
    const Request& req,
    t_outbox& out
) {
    auto push_resp = [&](Response&& resp) {
        resp.set_msg_id(req.msg_id());
        resp.set_entity_id(req.entity_id());
        out.emit(client_id, resp);
    };

    switch (req.client_req_case()) {
        case proto::Request::kTableMakePortReq: {
            auto table = m_resources.read()->get_table(guard, req.entity_id());
            proto::Response resp;
            auto* make_port = resp.mutable_table_make_port_resp();
            make_port->set_port_id(table->make_port());

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kTableDescribeReq: {
            auto table = m_resources.read()->get_table(guard, req.entity_id());
            const auto& cfg = req.table_describe_req().config();
            proto::Response resp;
            auto* out = resp.mutable_table_describe_resp();

            const auto& exprs = parse_expression_strings(cfg.expressions());
            std::vector<std::tuple<
                std::string,
                std::string,
                std::string,
                std::vector<std::pair<std::string, std::string>>>>
                legacy_exprs;

            legacy_exprs.reserve(exprs.size());
            for (const auto& expr : exprs) {
                legacy_exprs.emplace_back(
                    expr.expression_alias,
                    expr.expression,
                    expr.parse_expression_string,
                    std::vector<std::pair<std::string, std::string>>{
                        expr.column_id_map.begin(), expr.column_id_map.end()
                    }
                );
            }

            const auto& res = table->validate_expressions(legacy_exprs);
            for (const auto& [col, val] : res.get_expression_schema()) {
                (*out->mutable_expression_schema())[col] =
                    dtype_to_column_type(str_to_dtype(val));
            }

            const auto& errors = res.get_expression_errors();
            if (!errors.empty()) {
                for (const auto& [col_name, err] : errors) {
                    proto::ExpressionError proto_err;
                    *proto_err.mutable_error_message() = err.m_error_message;
                    proto_err.set_column(err.m_column);
                    proto_err.set_line(err.m_line);
                    (*out->mutable_expression_errors())[col_name] =
                        std::move(proto_err);
                }

                push_resp(std::move(resp));
                break;
            }

            try {
                auto built = build_view_config(table, cfg);
                auto* view = out->mutable_view();
                const auto schema = describe_view_schema(
                    *built.config, *built.schema, built.sides > 0
                );

                for (const auto& [name, type_str] : schema) {
                    (*view->mutable_schema())[name] =
                        dtype_to_column_type(str_to_dtype(type_str));
                }
            } catch (const PerspectiveException& e) {
                out->set_config_error(e.what());
            } catch (const std::exception& e) {
                out->set_config_error(e.what());
            }

            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kTableMakeViewReq: {
            auto table = m_resources.read()->get_table(guard, req.entity_id());
            const auto& r = req.table_make_view_req();
            auto built = build_view_config(table, r.config());
            const auto& schema = built.schema;
            const auto& config = built.config;
            const std::uint32_t sides = built.sides;
            const bool is_unit_context = built.is_unit_context;

            std::shared_ptr<ErasedView> erased_view;

            if (is_unit_context) {
                auto ctx =
                    make_context<t_ctxunit>(table, schema, config, r.view_id());
                auto view = std::make_shared<View<t_ctxunit>>(
                    table, ctx, r.view_id(), "|", config
                );
                erased_view = std::make_shared<CtxUnitView>(std::move(view));
            } else if (sides == 0) {
                auto ctx =
                    make_context<t_ctx0>(table, schema, config, r.view_id());
                auto view = std::make_shared<View<t_ctx0>>(
                    table, ctx, r.view_id(), "|", config
                );
                erased_view = std::make_shared<Ctx0View>(view);
            } else if (sides == 1) {
                auto ctx =
                    make_context<t_ctx1>(table, schema, config, r.view_id());
                auto view = std::make_shared<View<t_ctx1>>(
                    table, ctx, r.view_id(), "|", config
                );
                erased_view = std::make_shared<Ctx1View>(std::move(view));
            } else if (sides == 2) {
                auto ctx =
                    make_context<t_ctx2>(table, schema, config, r.view_id());
                auto view = std::make_shared<View<t_ctx2>>(
                    table, ctx, r.view_id(), "|", config
                );
                erased_view = std::make_shared<Ctx2View>(std::move(view));
            } else {
                PSP_COMPLAIN_AND_ABORT("Invalid number of sides");
            }

            m_resources.write()->host_view(
                guard, client_id, r.view_id(), req.entity_id(), erased_view
            );

            proto::Response resp;
            auto* make_view = resp.mutable_table_make_view_resp();
            make_view->set_view_id(r.view_id());
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewDeleteReq: {
            if (m_derived_engine.read()->has_dependents(req.entity_id())) {
                proto::Response resp;
                *resp.mutable_server_error()->mutable_message() =
                    "Cannot delete view: it is the source for a derived table";
                push_resp(std::move(resp));
                break;
            }

            const auto table_id =
                m_resources.read()->get_table_id_for_view(req.entity_id());
            const auto view_subs =
                m_resources.read()->get_view_on_delete_sub(req.entity_id());
            const auto view = m_resources.write()->delete_view(
                guard, client_id, req.entity_id()
            );

            for (const auto& sub : view_subs) {
                proto::Response resp;
                resp.mutable_view_on_delete_resp();
                resp.set_msg_id(sub.id);
                resp.set_entity_id(req.entity_id());
                out.emit(sub.client_id, resp);
            }

            proto::Response resp;
            resp.mutable_view_delete_resp();
            push_resp(std::move(resp));
            const auto deleted_id =
                m_resources.read()->get_ready_delete(table_id);
            if (deleted_id) {
                const auto table = m_resources.write()->delete_table(table_id);
                const auto table_subs =
                    m_resources.read()->get_table_on_delete_sub(table_id);
                for (const auto& sub : table_subs) {
                    proto::Response resp;
                    resp.mutable_table_on_delete_resp();
                    resp.set_msg_id(sub.id);
                    resp.set_entity_id(table_id);
                    out.emit(sub.client_id, resp);
                }

                // Notify the client which initially called delete
                proto::Response resp;
                resp.mutable_table_delete_resp();
                resp.set_msg_id(deleted_id->id);
                resp.set_entity_id(table_id);
                out.emit(deleted_id->client_id, resp);

                notify_hosted_tables_update(out);
            }

            break;
        }
        case proto::Request::kViewCollapseReq: {
            const auto& r = req.view_collapse_req();
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            auto num_changed = view->collapse(r.row_index());
            proto::Response resp;
            auto* collapse_resp = resp.mutable_view_collapse_resp();
            collapse_resp->set_num_changed(num_changed);
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewExpandReq: {
            const auto& r = req.view_expand_req();
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            auto num_changed = view->expand(r.row_index());
            proto::Response resp;
            auto* expand_resp = resp.mutable_view_expand_resp();
            expand_resp->set_num_changed(num_changed);
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewSetDepthReq: {
            const auto& r = req.view_set_depth_req();
            auto view = m_resources.read()->get_view(guard, req.entity_id());
            view->set_depth(r.depth());
            proto::Response resp;
            resp.mutable_view_set_depth_resp();
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewOnUpdateReq: {
            const auto view =
                m_resources.read()->get_view(guard, req.entity_id());
            Subscription sub_info;
            sub_info.id = req.msg_id();
            sub_info.client_id = client_id;
            m_resources.write()->create_view_on_update_sub(
                req.entity_id(), sub_info
            );
            if (req.view_on_update_req().has_mode()
                && req.view_on_update_req().mode()
                    == proto::ViewOnUpdateReq_Mode::ViewOnUpdateReq_Mode_ROW) {
                view->set_deltas_enabled(true);
            }
            break;
        }
        default:
            throw std::runtime_error("Unhandled request type");
    }
}

void
ProtoServer::_handle_unchecked_request(
    const t_write_guard* guard,
    std::uint32_t client_id,
    const Request& req,
    t_outbox& out
) {
    auto push_resp = [&](Response&& resp) {
        resp.set_msg_id(req.msg_id());
        resp.set_entity_id(req.entity_id());
        out.emit(client_id, resp);
    };

    switch (req.client_req_case()) {
        case proto::Request::kTableOnDeleteReq: {
            Subscription sub_info;
            sub_info.id = req.msg_id();
            sub_info.client_id = client_id;
            m_resources.write()->create_table_on_delete_sub(
                req.entity_id(), sub_info
            );
            break;
        }
        case proto::Request::kViewOnRemoveReq: {
            if (guard == nullptr) {
                throw PerspectiveViewNotFoundException();
            }

            Subscription sub_info;
            sub_info.id = req.msg_id();
            sub_info.client_id = client_id;
            const auto view =
                m_resources.read()->get_view(*guard, req.entity_id());
            m_resources.write()->create_view_on_remove_sub(
                req.entity_id(), sub_info
            );
            view->set_removes_enabled(true);
            const auto resources = m_resources.read();
            const auto table_id =
                resources->get_table_id_for_view(req.entity_id());
            resources->get_table(*guard, table_id)
                ->get_gnode()
                ->set_removes_enabled(
                    resources->table_has_on_remove_subs(table_id)
                );
            break;
        }
        case proto::Request::kViewRemoveOnRemoveReq: {
            if (guard == nullptr) {
                throw PerspectiveViewNotFoundException();
            }

            const auto sub_id = req.view_remove_on_remove_req().id();
            const auto& view_id = req.entity_id();
            const auto view = m_resources.read()->get_view(*guard, view_id);
            m_resources.write()->remove_view_on_remove_sub(
                view_id, sub_id, client_id
            );

            if (m_resources.read()->get_view_on_remove_sub(view_id).empty()) {
                view->set_removes_enabled(false);
            }

            const auto resources = m_resources.read();
            const auto table_id =
                resources->get_table_id_for_view(req.entity_id());
            resources->get_table(*guard, table_id)
                ->get_gnode()
                ->set_removes_enabled(
                    resources->table_has_on_remove_subs(table_id)
                );
            proto::Response resp;
            resp.mutable_view_remove_on_remove_resp();
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kTableRemoveDeleteReq: {
            auto sub_id = req.table_remove_delete_req().id();
            m_resources.write()->remove_table_on_delete_sub(
                req.entity_id(), sub_id, client_id
            );
            proto::Response resp;
            resp.mutable_table_remove_delete_resp();
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kViewOnDeleteReq: {
            Subscription sub_info;
            sub_info.id = req.msg_id();
            sub_info.client_id = client_id;
            m_resources.write()->create_view_on_delete_sub(
                req.entity_id(), sub_info
            );
            break;
        }
        case proto::Request::kViewRemoveDeleteReq: {
            auto sub_id = req.view_remove_delete_req().id();
            m_resources.write()->remove_view_on_delete_sub(
                req.entity_id(), sub_id, client_id
            );
            proto::Response resp;
            resp.mutable_view_remove_delete_resp();
            push_resp(std::move(resp));
            break;
        }
        case proto::Request::kTableDeleteReq: {
            // Prevent deleting a source table that feeds a join table
            auto dependents =
                m_join_engine.read()->get_dependent_join_tables(req.entity_id()
                );
            const bool is_join =
                m_join_engine.read()->is_join_table(req.entity_id());
            if (!dependents.empty() && !is_join) {
                proto::Response resp;
                std::stringstream ss;
                ss << "Cannot delete table: it is a source for join table \""
                   << dependents[0] << "\"";
                *resp.mutable_server_error()->mutable_message() = ss.str();
                push_resp(std::move(resp));
                break;
            }

            // If this is a join table being deleted, clean up join metadata
            if (is_join) {
                m_join_engine.write()->unregister_join(req.entity_id());
            }

            m_derived_engine.write()->unregister_table(req.entity_id());

            const auto is_immediate = req.table_delete_req().is_immediate();
            if (is_immediate
                || !m_resources.read()->table_has_views(req.entity_id())) {
                const auto table =
                    m_resources.write()->delete_table(req.entity_id());
                const auto subs =
                    m_resources.read()->get_table_on_delete_sub(req.entity_id()
                    );
                for (const auto& sub : subs) {
                    proto::Response resp;
                    resp.mutable_table_on_delete_resp();
                    resp.set_msg_id(sub.id);
                    resp.set_entity_id(req.entity_id());
                    out.emit(sub.client_id, resp);
                }

                proto::Response resp;
                resp.mutable_table_delete_resp();
                push_resp(std::move(resp));

                notify_hosted_tables_update(out);
            } else {
                m_resources.write()->mark_table_deleted(
                    req.entity_id(), client_id, req.msg_id()
                );

                // notify `on_hosted_tables_update` listeners — a lazily
                // marked table leaves the hosted set NOW (`get_table_ids`
                // filters it), and a listener releasing its `View`s is
                notify_hosted_tables_update(out);
            }

            break;
        }
        case proto::Request::kViewRemoveOnUpdateReq: {
            auto sub_id = req.view_remove_on_update_req().id();
            m_resources.write()->remove_view_on_update_sub(
                req.entity_id(), sub_id, client_id
            );

            proto::Response resp;
            resp.mutable_view_remove_on_update_resp();
            push_resp(std::move(resp));
            break;
        }
        default:
            throw std::runtime_error("Unhandled request type");
    }
}

void
ProtoServer::_handle_ingest_request(
    std::uint32_t client_id,
    const Request& req,
    t_changed_tables& changed,
    t_outbox& out
) {
    const auto& table_id = req.entity_id();
    proto::Response resp;
    resp.set_msg_id(req.msg_id());
    resp.set_entity_id(table_id);
    const auto group = m_resources.read()->get_table_group(table_id);
    const t_ingest_guard ingest(group);
    const auto decoder = m_resources.read()->get_decoder(ingest, table_id);
    if (m_join_engine.read()->is_join_table(table_id)) {
        resp.mutable_server_error()->set_message(
            "Cannot update a read-only join table"
        );
        out.emit(client_id, resp);
        return;
    }

    if (decoder.is_derived()) {
        resp.mutable_server_error()->set_message(
            "Cannot update a read-only derived table"
        );
        out.emit(client_id, resp);
        return;
    }

    std::unique_ptr<t_data_table> batch;
    t_uindex port_id = 0;
    switch (req.client_req_case()) {
        case proto::Request::kTableUpdateReq: {
            const auto& r = req.table_update_req();
            batch = decoder.decode_update(r.data());
            port_id = r.port_id();
            resp.mutable_table_update_resp();
            break;
        }
        case proto::Request::kTableReplaceReq: {
            batch = decoder.decode_replace(req.table_replace_req().data());
            resp.mutable_table_replace_resp();
            break;
        }
        case proto::Request::kTableRemoveReq: {
            batch = decoder.decode_remove(req.table_remove_req().data());
            resp.mutable_table_remove_resp();
            break;
        }
        default:
            throw std::runtime_error("Unhandled request type");
    }

    const t_write_guard guard(group);
    const auto table = m_resources.read()->get_table(guard, table_id);
    if (req.client_req_case() == proto::Request::kTableReplaceReq) {
        table->clear();
    }

    if (batch) {
        table->commit(*batch, port_id);
    }

    out.emit(client_id, resp);
    if (m_update_mode == UPDATE_IMMEDIATELY) {
        report_errors(out, client_id, 0, "", [&]() {
            flush(guard, table_id, changed, out);
        });
    } else {
        m_resources.write()->mark_table_dirty(guard, table_id);
    }
}

void
ProtoServer::_handle_make_table_request(
    std::uint32_t client_id,
    Request&& req,
    t_changed_tables& changed,
    t_outbox& out
) {
    const auto msg_id = req.msg_id();
    const auto entity_id = req.entity_id();
    auto push_resp = [&](Response&& resp) {
        resp.set_msg_id(msg_id);
        resp.set_entity_id(entity_id);
        out.emit(client_id, resp);
    };

    auto push_error = [&](const std::string& message) {
        proto::Response resp;
        resp.mutable_server_error()->set_message(message);
        push_resp(std::move(resp));
    };

    const auto already_exists = "Table \"" + entity_id + "\" already exists";
    const auto& r = req.make_table_req();
    if (m_resources.read()->has_table(entity_id)) {
        push_error(already_exists);
        return;
    }

    std::vector<std::string> index;
    std::uint32_t limit = std::numeric_limits<int>::max();
    bool has_limit = false;
    std::string make_error;
    std::shared_ptr<Table> table;
    const bool is_from_view =
        r.data().data_case() == proto::MakeTableData::kFromView;
    std::optional<proto::TableMetadata> metadata;
    if (r.options().has_metadata()) {
        metadata = r.options().metadata();
    }
    switch (r.options().make_table_type_case()) {
        case proto::MakeTableReq_MakeTableOptions::kMakeLimitTable: {
            limit = r.options().make_limit_table();
            has_limit = true;
            break;
        }
        case proto::MakeTableReq_MakeTableOptions::kMakeIndexTable: {
            index.push_back(r.options().make_index_table());
            break;
        }
        case proto::MakeTableReq_MakeTableOptions::
            kMakeCompositeIndexTable: {
            const auto& columns =
                r.options().make_composite_index_table().columns();
            index.assign(columns.begin(), columns.end());
            break;
        }
        case proto::MakeTableReq_MakeTableOptions::
            MAKE_TABLE_TYPE_NOT_SET:
            break;
    }

    // On-disk backing: native uses a memory-mapped file; WASM uses the
    // WasmFS/OPFS backend (`storage_impl_wasm.cpp`). The browser JS
    // bootstrap mounts OPFS at `/perspective` before any table is built.
    t_backing_store backing_store = r.options().page_to_disk()
        ? BACKING_STORE_DISK
        : BACKING_STORE_MEMORY;

    t_flatten_mode flatten;
    switch (r.options().list_flatten()) {
        case proto::LIST_FLATTEN_CARTESIAN:
            flatten.list = LIST_FLATTEN_CARTESIAN;
            break;
        case proto::LIST_FLATTEN_STRINGIFY:
            flatten.list = LIST_FLATTEN_STRINGIFY;
            break;
        case proto::LIST_FLATTEN_STRINGIFY_FORMATTED:
            flatten.list = LIST_FLATTEN_STRINGIFY_FORMATTED;
            break;
        case proto::LIST_FLATTEN_ZIP:
        default:
            flatten.list = LIST_FLATTEN_ZIP;
            break;
    }

    switch (r.options().struct_flatten()) {
        case proto::STRUCT_FLATTEN_STRINGIFY:
            flatten.structs = STRUCT_FLATTEN_STRINGIFY;
            break;
        case proto::STRUCT_FLATTEN_STRINGIFY_FORMATTED:
            flatten.structs = STRUCT_FLATTEN_STRINGIFY_FORMATTED;
            break;
        case proto::STRUCT_FLATTEN_PIVOT:
        default:
            flatten.structs = STRUCT_FLATTEN_PIVOT;
            break;
    }

    if (!r.options().has_map_flatten()) {
        switch (flatten.structs) {
            case STRUCT_FLATTEN_STRINGIFY:
                flatten.maps = MAP_FLATTEN_STRINGIFY;
                break;
            case STRUCT_FLATTEN_STRINGIFY_FORMATTED:
                flatten.maps = MAP_FLATTEN_STRINGIFY_FORMATTED;
                break;
            case STRUCT_FLATTEN_PIVOT:
            default:
                flatten.maps = MAP_FLATTEN_PIVOT;
                break;
        }
    } else {
        switch (r.options().map_flatten()) {
            case proto::MAP_FLATTEN_STRINGIFY:
                flatten.maps = MAP_FLATTEN_STRINGIFY;
                break;
            case proto::MAP_FLATTEN_STRINGIFY_FORMATTED:
                flatten.maps = MAP_FLATTEN_STRINGIFY_FORMATTED;
                break;
            case proto::MAP_FLATTEN_PIVOT:
            default:
                flatten.maps = MAP_FLATTEN_PIVOT;
                break;
        }
    }

    if (r.options().has_view_schema()
        && r.data().data_case() != proto::MakeTableData::kFromView) {
        push_error("`schema` is only valid when making a Table from a View");
        return;
    }

    auto group = std::make_shared<t_table_group>();
    std::optional<t_write_guard> guard;
    std::shared_ptr<t_derived_source> source;
    switch (r.data().data_case()) {
        case proto::MakeTableData::kFromView: {
            const auto& view_id = r.data().from_view();
            group = m_resources.read()->find_view_group(view_id);
            if (!group) {
                make_error = "View \"" + view_id + "\" does not exist";
                break;
            }

            guard.emplace(group);
            make_error = make_derived_table(
                *guard,
                r,
                !index.empty() || has_limit,
                backing_store,
                changed,
                out,
                table,
                source
            );
            break;
        }
        case proto::MakeTableData::kFromArrow: {
            std::string data = r.data().from_arrow();
            { auto _ = std::move(req); }

            table = Table::from_arrow(
                index,
                std::move(data),
                limit,
                backing_store,
                flatten
            );
            break;
        }
        case proto::MakeTableData::kFromCsv: {
            std::string data = r.data().from_csv();
            { auto _ = std::move(req); }

            table = Table::from_csv(
                index,
                std::move(data),
                limit,
                backing_store,
                flatten
            );
            break;
        }
        case proto::MakeTableData::kFromCols: {
            std::string data = r.data().from_cols();
            { auto _ = std::move(req); }

            table = Table::from_cols(
                index,
                std::move(data),
                limit,
                backing_store,
                flatten
            );
            break;
        }
        case proto::MakeTableData::kFromRows: {
            std::string data = r.data().from_rows();
            { auto _ = std::move(req); }

            table = Table::from_rows(
                index,
                std::move(data),
                limit,
                backing_store,
                flatten
            );
            break;
        }
        case proto::MakeTableData::kFromNdjson: {
            std::string data = r.data().from_ndjson();
            { auto _ = std::move(req); }

            table = Table::from_ndjson(
                index,
                std::move(data),
                limit,
                backing_store,
                flatten
            );
            break;
        }
        case proto::MakeTableData::kFromSchema: {
            std::vector<std::string> columns;
            std::vector<t_dtype> types;
            const auto& schema = r.data().from_schema().schema();
            for (const auto& it : schema) {
                columns.push_back(it.name());
                types.push_back(column_type_to_dtype(it.type()));
            }

            t_schema table_schema(columns, types);
            table = Table::from_schema(
                index,
                table_schema,
                limit,
                backing_store,
                flatten
            );
            break;
        }
        case proto::MakeTableData::DATA_NOT_SET: {
            PSP_COMPLAIN_AND_ABORT("MakeTableReq malformed");
            break;
        }
    }

    if (make_error.empty() && metadata) {
        const auto table_schema = table->get_schema();
        for (const auto& [name, _] : metadata->columns()) {
            if (!table_schema.has_column(name)) {
                std::stringstream ss;
                ss << "Table \"" << entity_id << "\" has no column \""
                   << name << "\"";
                make_error = ss.str();
                break;
            }
        }
    }

    if (make_error.empty()) {
        const auto resources = m_resources.write();
        if (!resources->host_table(entity_id, table, group)) {
            make_error = already_exists;
        } else if (metadata) {
            resources->host_table_metadata(entity_id, std::move(*metadata));
        } else if (is_from_view) {
            resources->inherit_column_metadata(
                entity_id,
                resources->get_table_id_for_view(r.data().from_view())
            );
        }
    }

    if (!make_error.empty()) {
        if (source && table) {
            source->detach();
        }

        push_error(make_error);
        return;
    }

    if (source) {
        m_derived_engine.write()->register_table(
            r.data().from_view(), entity_id, source
        );
    }

    proto::Response resp;
    resp.mutable_make_table_resp();
    push_resp(std::move(resp));
    notify_hosted_tables_update(out);
}

void
ProtoServer::_handle_make_join_table_request(
    std::uint32_t client_id, const Request& req, t_outbox& out
) {
    const auto& entity_id = req.entity_id();
    const auto& r = req.make_join_table_req();
    auto push_resp = [&](Response&& resp) {
        resp.set_msg_id(req.msg_id());
        resp.set_entity_id(entity_id);
        out.emit(client_id, resp);
    };

    auto push_error = [&](const std::string& message) {
        proto::Response resp;
        resp.mutable_server_error()->set_message(message);
        push_resp(std::move(resp));
    };

    const auto already_exists = "Table \"" + entity_id + "\" already exists";
    if (m_resources.read()->has_table(entity_id)) {
        push_error(already_exists);
        return;
    }

    auto join = std::make_shared<t_join>();
    join->def = JoinDef{
        r.left_table_id(),
        r.right_table_id(),
        r.on_column(),
        r.right_on_column().empty() ? r.on_column() : r.right_on_column(),
        r.join_type()
    };

    join->join_group = std::make_shared<t_table_group>();
    join->left_group =
        m_resources.read()->find_table_group(join->def.left_table_id);
    if (!join->left_group) {
        push_error("Table \"" + join->def.left_table_id + "\" not found");
        return;
    }

    join->right_group =
        m_resources.read()->find_table_group(join->def.right_table_id);
    if (!join->right_group) {
        push_error("Table \"" + join->def.right_table_id + "\" not found");
        return;
    }

    const t_ingest_guard ingest(join->join_group);
    t_join_guard guard(join->left_group, join->right_group, join->join_group);
    const auto left_table =
        m_resources.read()->find_table(guard.left(), join->def.left_table_id);
    if (!left_table) {
        push_error("Table \"" + join->def.left_table_id + "\" not found");
        return;
    }

    const auto right_table =
        m_resources.read()->find_table(guard.right(), join->def.right_table_id);
    if (!right_table) {
        push_error("Table \"" + join->def.right_table_id + "\" not found");
        return;
    }

    const auto result =
        JoinEngine::make_join_table(join->def, *left_table, *right_table);
    if (!result.ok()) {
        push_error(result.error);
        return;
    }

    JoinEngine::recompute(
        guard, *join, *left_table, *right_table, *result.table
    );

    // Process the join table so its gnode state is up to date
    result.table->get_pool()->_process();
    bool hosted = false;
    {
        const auto resources = m_resources.write();
        hosted =
            resources->host_table(entity_id, result.table, join->join_group);
        if (hosted) {
            resources->inherit_column_metadata(
                entity_id, join->def.left_table_id
            );
            resources->inherit_column_metadata(
                entity_id, join->def.right_table_id
            );
        }
    }

    if (!hosted) {
        push_error(already_exists);
        return;
    }

    m_join_engine.write()->register_join(entity_id, join);
    proto::Response resp;
    resp.mutable_make_join_table_resp();
    push_resp(std::move(resp));
    notify_hosted_tables_update(out);
}

void
ProtoServer::_handle_request(
    std::uint32_t client_id,
    Request&& req,
    t_changed_tables& changed,
    t_outbox& out
) {
    const auto& entity_id = req.entity_id();
    const auto access = access_mode(req.client_req_case());
    if (m_update_mode == UPDATE_ON_POLL_OR_READ
        && reads_updates(req.client_req_case())) {
        const bool is_view =
            access == ACCESS_VIEW_READ || access == ACCESS_VIEW_WRITE;
        const auto table_id = is_view
            ? m_resources.read()->get_table_id_for_view(entity_id)
            : entity_id;
        _flush_pending(table_id, changed, out);
    }

    switch (access) {
        case ACCESS_REGISTRY: {
            _handle_registry_request(client_id, req, out);
            return;
        }
        case ACCESS_TABLE_READ: {
            const auto group = m_resources.read()->get_table_group(entity_id);
            const t_read_guard guard(group);
            _handle_read_request(guard, client_id, req, out);
            return;
        }
        case ACCESS_VIEW_READ: {
            const auto group = m_resources.read()->get_view_group(entity_id);
            const t_read_guard guard(group);
            _handle_read_request(guard, client_id, req, out);
            return;
        }
        case ACCESS_TABLE_WRITE: {
            const auto group = m_resources.read()->get_table_group(entity_id);
            const t_write_guard guard(group);
            _handle_write_request(guard, client_id, req, out);
            return;
        }
        case ACCESS_VIEW_WRITE: {
            const auto group = m_resources.read()->get_view_group(entity_id);
            const t_write_guard guard(group);
            _handle_write_request(guard, client_id, req, out);
            return;
        }
        case ACCESS_TABLE_UNCHECKED: {
            const auto group = m_resources.read()->find_table_group(entity_id);
            std::optional<t_write_guard> guard;
            if (group) {
                guard.emplace(group);
            }

            _handle_unchecked_request(
                guard ? &*guard : nullptr, client_id, req, out
            );
            return;
        }
        case ACCESS_VIEW_UNCHECKED: {
            const auto group = m_resources.read()->find_view_group(entity_id);
            std::optional<t_write_guard> guard;
            if (group) {
                guard.emplace(group);
            }

            _handle_unchecked_request(
                guard ? &*guard : nullptr, client_id, req, out
            );
            return;
        }
        case ACCESS_TABLE_INGEST:
            return _handle_ingest_request(client_id, req, changed, out);
        case ACCESS_MAKE_TABLE:
            return _handle_make_table_request(
                client_id, std::move(req), changed, out
            );
        case ACCESS_MAKE_JOIN_TABLE: {
            _handle_make_join_table_request(client_id, req, out);
            return;
        }
    }

    throw std::runtime_error("Unhandled request type");
}

void
ProtoServer::flush(
    const t_write_guard& guard,
    const ServerResources::t_id& table_id,
    t_changed_tables& changed,
    t_outbox& out
) {
    const auto table = m_resources.read()->get_table(guard, table_id);
    _mark_changed(guard, table_id, changed);
    table->get_pool()->_process([&](auto port_id) {
        _notify_table(guard, table, table_id, port_id, changed, out);
    });

    if (m_resources.read()->is_table_dirty(table_id)) {
        m_resources.write()->mark_table_clean(guard, table_id);
    }
}

void
ProtoServer::_flush_pending(
    const ServerResources::t_id& table_id,
    t_changed_tables& changed,
    t_outbox& out
) {
    const auto group = m_resources.read()->get_table_group(table_id);
    const t_write_guard guard(group);
    const auto root_id = _root_table_id(guard, table_id);
    if (m_resources.read()->is_table_dirty(root_id)) {
        flush(guard, root_id, changed, out);
    }
}

void
ProtoServer::_mark_changed(
    const t_write_guard& guard,
    const ServerResources::t_id& table_id,
    t_changed_tables& changed
) const {
    changed.insert(table_id);
    m_join_engine.read()->invalidate_right_index(guard, table_id);
}

void
ProtoServer::step_joins(t_changed_tables&& changed, t_outbox& out) {
    std::deque<ServerResources::t_id> queue;
    auto enqueue = [&](const t_changed_tables& tables) {
        const auto joins = m_join_engine.read();
        for (const auto& table_id : tables.ids()) {
            for (auto& join_id : joins->get_dependent_join_tables(table_id)) {
                if (std::find(queue.begin(), queue.end(), join_id)
                    == queue.end()) {
                    queue.push_back(std::move(join_id));
                }
            }
        }
    };

    enqueue(changed);
    while (!queue.empty()) {
        const auto join_id = std::move(queue.front());
        queue.pop_front();
        const auto join = m_join_engine.read()->get_join(join_id);
        if (join) {
            t_changed_tables next;
            _step_join(join_id, *join, next, out);
            enqueue(next);
        }
    }
}

void
ProtoServer::_step_join(
    const ServerResources::t_id& join_id,
    t_join& join,
    t_changed_tables& changed,
    t_outbox& out
) {
    t_join_guard guard(join.left_group, join.right_group, join.join_group);
    if (m_join_engine.read()->get_join(join_id).get() != &join) {
        return;
    }

    const auto left_table =
        m_resources.read()->find_table(guard.left(), join.def.left_table_id);
    const auto right_table =
        m_resources.read()->find_table(guard.right(), join.def.right_table_id);
    const auto join_table =
        m_resources.read()->find_table(guard.join(), join_id);
    if (!left_table || !right_table || !join_table) {
        return;
    }

    JoinEngine::recompute(guard, join, *left_table, *right_table, *join_table);
    flush(guard.join(), join_id, changed, out);
}

static std::shared_ptr<std::string>
removed_keys_to_arrow(
    const std::shared_ptr<Table>& table,
    const std::shared_ptr<t_data_table>& removed
) {
    const auto pkey = removed->get_const_column("psp_pkey");
    std::vector<t_tscalar> pkeys;
    pkeys.reserve(removed->size());
    for (t_uindex ridx = 0; ridx < removed->size(); ++ridx) {
        pkeys.push_back(pkey->get_scalar(ridx));
    }

    return pkeys_to_index_arrow(*table, pkeys);
}

void
ProtoServer::_notify_table(
    const t_write_guard& guard,
    const std::shared_ptr<Table>& table,
    const ServerResources::t_id& table_id,
    t_uindex port_id,
    t_changed_tables& changed,
    t_outbox& out
) {
    const auto removed = table->get_gnode()->get_removed_pkeys();
    const bool has_removes =
        !table->get_index().empty() && removed && removed->size() > 0;
    std::shared_ptr<std::string> removed_indices;

    // record changes per port.
    const auto view_ids = m_resources.read()->get_view_ids(table_id);
    for (const auto& view_id : view_ids) {
        const auto view = m_resources.read()->get_view(guard, view_id);
        const auto remove_subs =
            m_resources.read()->get_view_on_remove_sub(view_id);
        if (!remove_subs.empty()) {
            const bool flat = view->sides() == 0;
            auto emit = [&](const std::shared_ptr<std::string>& indices,
                            proto::ViewOnRemoveResp::Cause cause) {
                for (const auto& subscription : remove_subs) {
                    Response resp;
                    resp.set_msg_id(subscription.id);
                    resp.set_entity_id(view_id);
                    auto* r = resp.mutable_view_on_remove_resp();
                    r->set_port_id(port_id);
                    r->set_cause(cause);
                    *r->mutable_indices() = *indices;
                    out.emit(subscription.client_id, resp);
                }
            };

            if (flat && has_removes) {
                if (!removed_indices) {
                    removed_indices = removed_keys_to_arrow(table, removed);
                }

                emit(removed_indices, proto::ViewOnRemoveResp::KEY);
            }

            auto left = view->take_removed_rows();
            if (left) {
                emit(
                    left,
                    flat ? proto::ViewOnRemoveResp::FILTER
                         : proto::ViewOnRemoveResp::GROUP
                );
            }
        }

        const auto subscriptions =
            m_resources.read()->get_view_on_update_sub(view_id);
        for (const auto& subscription : subscriptions) {
            Response resp;
            resp.set_msg_id(subscription.id);
            resp.set_entity_id(view_id);
            auto* r = resp.mutable_view_on_update_resp();
            r->set_port_id(port_id);
            r->set_reset(table->get_gnode()->get_was_reset());
            if (view->get_deltas_enabled()) {
                *r->mutable_delta() = *view->get_row_delta_as_arrow();
            }

            out.emit(subscription.client_id, resp);
        }
    }

    for (const auto& view_id : view_ids) {
        const auto dependents =
            m_derived_engine.read()->get_dependents(view_id);
        for (const auto& [child_id, source] : dependents) {
            const bool notify = m_resources.read()->table_has_views(child_id);
            if (source->step(notify)) {
                _mark_changed(guard, child_id, changed);
                _notify_table(
                    guard, source->child(), child_id, 0, changed, out
                );
            }
        }
    }
}

void
ProtoServer::notify_hosted_tables_update(t_outbox& out) const {
    const auto resources = m_resources.read();
    std::optional<proto::GetHostedTablesResp> listing;
    for (const auto& subscription :
         resources->get_on_hosted_tables_update_sub()) {
        Response resp;
        resp.set_msg_id(subscription.id);
        if (subscription.metadata) {
            if (!listing) {
                listing.emplace();
                resources->fill_hosted_tables(&*listing, true);
            }

            *resp.mutable_get_hosted_tables_resp() = *listing;
        }

        out.emit(subscription.client_id, resp);
    }
}

std::string
ProtoServer::make_derived_table(
    const t_write_guard& guard,
    const proto::MakeTableReq& req,
    bool has_identity_options,
    t_backing_store backing_store,
    t_changed_tables& changed,
    t_outbox& out,
    std::shared_ptr<Table>& table,
    std::shared_ptr<t_derived_source>& source
) {
    const auto& view_id = req.data().from_view();
    if (!m_resources.read()->has_view(view_id)) {
        return "View \"" + view_id + "\" does not exist";
    }

    if (has_identity_options) {
        return "`index` and `limit` cannot be set on a Table made from a View";
    }

    const auto parent_id = m_resources.read()->get_table_id_for_view(view_id);
    const auto parent = m_resources.read()->get_table(guard, parent_id);
    const auto root_id = _root_table_id(guard, parent_id);
    if (m_resources.read()->is_table_dirty(root_id)) {
        flush(guard, root_id, changed, out);
    }

    const auto view = m_resources.read()->get_view(guard, view_id);
    source = view->make_derived_source(parent);
    t_schema schema = source->infer_schema();
    if (req.options().has_view_schema()) {
        std::vector<std::string> names;
        std::vector<t_dtype> types;
        for (const auto& it : req.options().view_schema().schema()) {
            t_dtype dtype = column_type_to_dtype(it.type());
            if (schema.has_column(it.name())) {
                t_dtype inferred = schema.get_dtype(it.name());
                if (dtype_to_column_type(inferred) != it.type()) {
                    return "Column \"" + it.name()
                        + "\" does not have the type of the View's column";
                }

                dtype = inferred;
            }

            names.push_back(it.name());
            types.push_back(dtype);
        }

        schema = t_schema(names, types);
    }

    std::vector<std::string> index = source->index();
    for (const auto& name : index) {
        if (!schema.has_column(name)) {
            index.clear();
            break;
        }
    }

    table = Table::make_derived(
        schema,
        source->pkey_dtype(),
        index,
        source->limit(),
        source->pkey_codec(),
        backing_store
    );

    source->attach(table);
    return "";
}

ServerResources::t_id
ProtoServer::_root_table_id(
    const t_write_guard& guard, const ServerResources::t_id& table_id
) const {
    ServerResources::t_id id = table_id;
    while (auto view_id = m_derived_engine.read()->parent_view_of(id)) {
        id = m_resources.read()->get_table_id_for_view(*view_id);
    }

    return id;
}

} // namespace perspective::server

const char*
perspective::sort_op_str_from_proto(proto::SortOp sort_op) {
    switch (sort_op) {
        case proto::SORT_NONE:
            return "none";
        case proto::SORT_ASC:
            return "asc";
        case proto::SORT_DESC:
            return "desc";
        case proto::SORT_ASC_ABS:
            return "asc abs";
        case proto::SORT_DESC_ABS:
            return "desc abs";
        case proto::SORT_COL_ASC:
            return "col asc";
        case proto::SORT_COL_DESC:
            return "col desc";
        case proto::SORT_COL_ASC_ABS:
            return "col asc abs";
        case proto::SORT_COL_DESC_ABS:
            return "col desc abs";
        default:
            PSP_COMPLAIN_AND_ABORT("Invalid sort op");
            return "none";
    }
}

perspective::proto::SortOp
perspective::sort_op_to_proto(perspective::t_sorttype sort_op) {
    switch (sort_op) {
        case perspective::t_sorttype::SORTTYPE_ASCENDING:
            return perspective::proto::SORT_ASC;
        case perspective::t_sorttype::SORTTYPE_DESCENDING:
            return perspective::proto::SORT_DESC;
        case perspective::t_sorttype::SORTTYPE_NONE:
            return perspective::proto::SORT_NONE;
        case perspective::t_sorttype::SORTTYPE_ASCENDING_ABS:
            return perspective::proto::SORT_ASC_ABS;
        case perspective::t_sorttype::SORTTYPE_DESCENDING_ABS:
            return perspective::proto::SORT_DESC_ABS;
    }
    PSP_COMPLAIN_AND_ABORT("Invalid sort op");
}
