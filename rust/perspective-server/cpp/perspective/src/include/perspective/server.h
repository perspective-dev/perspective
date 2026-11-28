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

#include "perspective/base.h"
#include "perspective/exports.h"
#include "perspective/join_engine.h"
#include "perspective/derived_source.h"
#include "perspective/raw_types.h"
#include "perspective/schema.h"
#include "perspective/view.h"
#include "perspective/view_config.h"
#include <cstdint>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <tsl/hopscotch_set.h>
#include <utility>
#include <perspective/table.h>
#include <string>
#include <tsl/hopscotch_map.h>
#include <perspective.pb.h>

namespace perspective {

enum ErrorType {};

class Error {
public:
    Error(std::string message) : m_message(std::move(message)) {}

    [[nodiscard]]
    std::string
    message() const {
        return m_message;
    }

    std::string m_message;
    ErrorType m_err_type;
};

template <typename T, typename E>
class Result {
private:
    std::variant<T, E> result;
    bool is_ok;

public:
    // Constructor for success
    Result(T value) : result(value), is_ok(true) {}

    // Constructor for error
    Result(E error) : result(error), is_ok(false) {}

    // Check if it's ok or an error
    [[nodiscard]]
    bool
    isOk() const {
        return is_ok;
    }
    [[nodiscard]]
    bool
    isError() const {
        return !is_ok;
    }

    // Getters for value and error
    T
    unsafe_get_value() const {
        if (is_ok) {
            return std::get<T>(result);
        }
        PSP_COMPLAIN_AND_ABORT("Attempted to get value from an error result");
    }

    E
    unsafe_get_error() const {
        if (!is_ok) {
            return std::get<E>(result);
        }
        PSP_COMPLAIN_AND_ABORT("Attempted to get error from an ok result");
    }

    // Enforce checking by accepting handlers for both cases
    template <typename R>
    void
    match(
        std::function<R(const T&)> handleValue,
        std::function<R(const E&)> handleError
    ) const {
        if (is_ok) {
            return handleValue(std::get<T>(result));
        }
        return handleError(std::get<E>(result));
    }

    template <typename A, typename B>
    [[nodiscard]]
    Result<B, E>
    flat_map(std::function<B(A)> f) const {
        return match(
            [&](const T& value) { return Result<B, E>(f(value)); },
            [&](const E& error) { return Result<B, E>(error); }
        );
    }
};

const char* sort_op_str_from_proto(proto::SortOp sort_op);
proto::SortOp sort_op_to_proto(t_sorttype sort_op);

/**
 * @brief Create a new context of type `CTX_T`, which will be one of 3
 * types:
 *
 * `t_ctx0`, `t_ctx1`, `t_ctx2`.
 *
 *
 * Contexts contain the underlying aggregates, sort specifications, filter
 * terms, and other metadata allowing for data manipulation and view
 * creation.
 *
 * @return std::shared_ptr<CTX_T>
 */
template <typename CTX_T>
std::shared_ptr<CTX_T> make_context(
    std::shared_ptr<Table> table,
    std::shared_ptr<t_schema> schema,
    std::shared_ptr<t_view_config> view_config,
    const std::string& name
);

namespace server {

    class PERSPECTIVE_EXPORT ErasedView {
    public:
        virtual ~ErasedView() = default;

        [[nodiscard]]
        virtual std::map<std::string, std::string> schema() const = 0;

        [[nodiscard]]
        virtual std::uint32_t num_rows() const = 0;
        [[nodiscard]]
        virtual std::uint32_t num_columns() const = 0;
        [[nodiscard]]
        virtual std::shared_ptr<t_view_config> get_view_config() const = 0;

        [[nodiscard]]
        virtual std::shared_ptr<std::string> to_arrow(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col,
            bool emit_group_by = true,
            t_arrow_compression compression = t_arrow_compression::LZ4,
            bool machine_column_names = false
        ) const = 0;

        [[nodiscard]]
        virtual std::string to_rows(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col,
            t_uindex hidden,
            bool is_formatted,
            bool get_pkeys,
            bool get_ids,
            t_uindex num_sides,
            bool has_row_path,
            std::string nidx,
            t_uindex columns_length,
            t_uindex group_by_length
        ) const = 0;

        [[nodiscard]]
        virtual std::string to_ndjson(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col,
            t_uindex hidden,
            bool is_formatted,
            bool get_pkeys,
            bool get_ids,
            t_uindex num_sides,
            bool has_row_path,
            std::string nidx,
            t_uindex columns_length,
            t_uindex group_by_length
        ) const = 0;

        [[nodiscard]]
        virtual std::string to_columns(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col,
            t_uindex hidden,
            bool is_formatted,
            bool get_pkeys,
            bool get_ids,
            t_uindex num_sides,
            bool has_row_path,
            std::string nidx,
            t_uindex columns_length,
            t_uindex group_by_length
        ) const = 0;

        [[nodiscard]]
        virtual std::shared_ptr<std::string> to_csv(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col
        ) const = 0;

        [[nodiscard]]
        virtual std::uint32_t sides() const = 0;

        [[nodiscard]]
        virtual std::shared_ptr<t_derived_source>
        make_derived_source(const std::shared_ptr<Table>& parent) const = 0;

        [[nodiscard]]
        virtual std::vector<std::vector<t_tscalar>>
        column_paths(t_uindex start_col, t_uindex end_col) const = 0;

        [[nodiscard]]
        virtual std::map<std::string, std::string>
        expression_schema() const = 0;

        [[nodiscard]]
        virtual std::pair<t_tscalar, t_tscalar>
        get_min_max(const std::string& col_name) const = 0;

        [[nodiscard]]
        virtual std::shared_ptr<std::string> get_row_delta_as_arrow() const = 0;

        virtual void set_deltas_enabled(bool enabled_state) = 0;
        [[nodiscard]]
        virtual bool get_deltas_enabled() const = 0;

        virtual void set_removes_enabled(bool enabled_state) = 0;
        [[nodiscard]]
        virtual std::shared_ptr<std::string> take_removed_rows() = 0;

        virtual t_index collapse(std::int32_t row_idx) = 0;

        virtual t_index expand(std::int32_t row_idx) = 0;

        virtual void set_depth(std::int32_t depth) = 0;
    };

    template <typename CTX_T>
    class PERSPECTIVE_EXPORT CtxViewBase : public ErasedView {
    public:
        CtxViewBase() = delete;
        CtxViewBase(std::shared_ptr<View<CTX_T>> view) : m_view(view) {}

        [[nodiscard]]
        std::map<std::string, std::string>
        schema() const override {
            return m_view->schema();
        }

        [[nodiscard]]
        std::uint32_t
        num_rows() const override {
            return m_view->num_rows();
        }

        [[nodiscard]]
        std::uint32_t
        num_columns() const override {
            return m_view->num_columns();
        }

        [[nodiscard]]
        std::shared_ptr<t_view_config>
        get_view_config() const override {
            return m_view->get_view_config();
        }

        [[nodiscard]]
        std::shared_ptr<std::string>
        to_arrow(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col,
            bool emit_group_by = true,
            t_arrow_compression compression = t_arrow_compression::LZ4,
            bool machine_column_names = false
        ) const override {
            return m_view->to_arrow(
                start_row,
                end_row,
                start_col,
                end_col,
                emit_group_by,
                compression,
                machine_column_names
            );
        }

        [[nodiscard]]
        std::string
        to_rows(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col,
            t_uindex hidden,
            bool is_formatted,
            bool get_pkeys,
            bool get_ids,
            t_uindex num_sides,
            bool has_row_path,
            std::string nidx,
            t_uindex columns_length,
            t_uindex group_by_length
        ) const override {
            return m_view->to_rows(
                start_row,
                end_row,
                start_col,
                end_col,
                hidden,
                is_formatted,
                get_pkeys,
                get_ids,
                num_sides,
                has_row_path,
                nidx,
                columns_length,
                group_by_length
            );
        }

        [[nodiscard]]
        std::string
        to_ndjson(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col,
            t_uindex hidden,
            bool is_formatted,
            bool get_pkeys,
            bool get_ids,
            t_uindex num_sides,
            bool has_row_path,
            std::string nidx,
            t_uindex columns_length,
            t_uindex group_by_length
        ) const override {
            return m_view->to_ndjson(
                start_row,
                end_row,
                start_col,
                end_col,
                hidden,
                is_formatted,
                get_pkeys,
                get_ids,
                num_sides,
                has_row_path,
                nidx,
                columns_length,
                group_by_length
            );
        }

        [[nodiscard]]
        std::string
        to_columns(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col,
            t_uindex hidden,
            bool is_formatted,
            bool get_pkeys,
            bool get_ids,
            t_uindex num_sides,
            bool has_row_path,
            std::string nidx,
            t_uindex columns_length,
            t_uindex group_by_length
        ) const override {
            return m_view->to_columns(
                start_row,
                end_row,
                start_col,
                end_col,
                hidden,
                is_formatted,
                get_pkeys,
                get_ids,
                num_sides,
                has_row_path,
                nidx,
                columns_length,
                group_by_length
            );
        }

        [[nodiscard]]
        std::shared_ptr<std::string>
        to_csv(
            t_uindex start_row,
            t_uindex end_row,
            t_uindex start_col,
            t_uindex end_col
        ) const override {
            return m_view->to_csv(start_row, end_row, start_col, end_col);
        }

        [[nodiscard]]
        std::uint32_t
        sides() const override {
            return m_view->sides();
        }

        [[nodiscard]]
        std::shared_ptr<t_derived_source>
        make_derived_source(const std::shared_ptr<Table>& parent
        ) const override {
            return perspective::make_derived_source(m_view, parent);
        }

        [[nodiscard]]
        std::vector<std::vector<t_tscalar>>
        column_paths(t_uindex start_col, t_uindex end_col) const override {
            return m_view->column_paths(start_col, end_col);
        }

        [[nodiscard]]
        std::map<std::string, std::string>
        expression_schema() const override {
            return m_view->expression_schema();
        }

        [[nodiscard]]
        std::pair<t_tscalar, t_tscalar>
        get_min_max(const std::string& col_name) const override {
            return m_view->get_min_max(col_name);
        }

        [[nodiscard]]
        std::shared_ptr<std::string>
        get_row_delta_as_arrow() const override {
            auto delta = m_view->get_row_delta();
            return m_view->data_slice_to_arrow(
                delta, true, t_arrow_compression::NONE
            );
        }

        void
        set_deltas_enabled(bool enabled_state) override {
            m_view->get_context()->set_deltas_enabled(enabled_state);
        }

        [[nodiscard]]
        bool
        get_deltas_enabled() const override {
            return m_view->get_context()->get_deltas_enabled();
        }

        void
        set_removes_enabled(bool enabled_state) override {
            m_view->set_removes_enabled(enabled_state);
        }

        [[nodiscard]]
        std::shared_ptr<std::string>
        take_removed_rows() override {
            return m_view->take_removed_rows();
        }

        t_index
        collapse(std::int32_t row_idx) override {
            return m_view->collapse(row_idx);
        }

        t_index
        expand(std::int32_t row_idx) override {
            auto num_pivots =
                m_view->get_view_config()->get_row_pivots().size();
            return m_view->expand(row_idx, num_pivots);
        }

        void
        set_depth(std::int32_t depth) override {
            auto num_pivots =
                m_view->get_view_config()->get_row_pivots().size();
            m_view->set_depth(depth, num_pivots);
        }

    private:
        std::shared_ptr<View<CTX_T>> m_view;
    };

    class PERSPECTIVE_EXPORT CtxUnitView : public CtxViewBase<t_ctxunit> {
    public:
        using CtxViewBase<t_ctxunit>::CtxViewBase;
    };
    class PERSPECTIVE_EXPORT Ctx0View : public CtxViewBase<t_ctx0> {
    public:
        using CtxViewBase<t_ctx0>::CtxViewBase;
    };
    class PERSPECTIVE_EXPORT Ctx1View : public CtxViewBase<t_ctx1> {
    public:
        using CtxViewBase<t_ctx1>::CtxViewBase;
    };
    class PERSPECTIVE_EXPORT Ctx2View : public CtxViewBase<t_ctx2> {
    public:
        using CtxViewBase<t_ctx2>::CtxViewBase;
    };

    struct Subscription {
        uint32_t id;
        uint32_t client_id;

        /**
         * @brief For an `on_hosted_tables_update` subscription, whether each
         * push carries the hosted tables with their metadata.
         */
        bool metadata = false;
    };

    /**
     * @brief ServerResources is a container for all the resources that the
     * server requires.
     */
    /**
     * @brief The `Table`s derived from `View`s, and the sources feeding them.
     */
    class PERSPECTIVE_EXPORT DerivedTableEngine {
    public:
        using t_id = std::string;

        void register_table(
            const t_id& view_id,
            const t_id& table_id,
            std::shared_ptr<t_derived_source> source
        );

        void unregister_table(const t_id& table_id);

        bool has_dependents(const t_id& view_id) const;

        /**
         * @brief The id of the `View` that `table_id` is derived from, if
         * it is derived at all.
         */
        std::optional<t_id> parent_view_of(const t_id& table_id) const;

        std::vector<std::pair<t_id, std::shared_ptr<t_derived_source>>>
        get_dependents(const t_id& view_id) const;

    private:
        struct t_entry {
            t_id m_view_id;
            std::shared_ptr<t_derived_source> m_source;
        };

        std::multimap<t_id, t_id> m_view_to_tables;
        tsl::hopscotch_map<t_id, t_entry> m_tables;

#ifdef PSP_PARALLEL_FOR
        mutable std::shared_mutex m_lock;
#endif
    };

    class PERSPECTIVE_EXPORT ServerResources {
    public:
        using t_id = std::string;

        /**
         * @brief Store a table that will be fully managed by the server.
         *
         * @param table The table to store.
         */
        void host_table(const t_id& id, std::shared_ptr<Table> table);
        void host_view(
            const std::uint32_t& client_id,
            const t_id& id,
            const t_id& table_id,
            std::shared_ptr<ErasedView> view
        );

        std::shared_ptr<Table> get_table(const t_id& id);
        std::shared_ptr<Table> get_table_for_view(const t_id& view_id);
        t_id get_table_id_for_view(const t_id& view_id);
        std::vector<t_id> get_view_ids(const t_id& table_id);
        bool has_view(const t_id& id);
        bool has_table(const t_id& id);
        std::shared_ptr<ErasedView> get_view(const t_id& id);
        std::vector<t_id> get_table_ids();

        void delete_view(const std::uint32_t& client_id, const t_id& id);
        void delete_table(const t_id& id);

        /**
         * @brief The metadata a table was created with, if any.
         */
        std::optional<proto::TableMetadata>
        get_table_metadata(const t_id& table_id);

        /**
         * @brief Record a table's metadata, without empty descriptions.
         */
        void
        host_table_metadata(const t_id& table_id, proto::TableMetadata metadata);

        /**
         * @brief Give a table the column metadata of each same-named column of
         * `source_id` which it does not already have.
         */
        void
        inherit_column_metadata(const t_id& table_id, const t_id& source_id);

        /**
         * @brief Fill `resp` with every hosted table, with its metadata when
         * `metadata` is set.
         */
        void fill_hosted_tables(proto::GetHostedTablesResp* resp, bool metadata);

        // `on_update()`
        void create_view_on_update_sub(const t_id& view_id, Subscription sub);
        std::vector<Subscription> get_view_on_update_sub(const t_id& view_id);
        void remove_view_on_update_sub(
            const t_id& view_id, std::uint32_t sub_id, std::uint32_t client_id
        );
        void drop_view_on_update_sub(const t_id& view_id);

        // `Table::on_delete()`
        void create_table_on_delete_sub(const t_id& table_id, Subscription sub);
        std::vector<Subscription> get_table_on_delete_sub(const t_id& table_id);
        void remove_table_on_delete_sub(
            const t_id& table_id, std::uint32_t sub_id, std::uint32_t client_id
        );

        // `View::on_remove()`
        void create_view_on_remove_sub(const t_id& view_id, Subscription sub);
        std::vector<Subscription> get_view_on_remove_sub(const t_id& view_id);
        void remove_view_on_remove_sub(
            const t_id& view_id, std::uint32_t sub_id, std::uint32_t client_id
        );
        void drop_view_on_remove_sub(const t_id& view_id);
        bool table_has_on_remove_subs(const t_id& table_id);

        // `View::on_delete()`
        void create_view_on_delete_sub(const t_id& view_id, Subscription sub);
        std::vector<Subscription> get_view_on_delete_sub(const t_id& view_id);
        void remove_view_on_delete_sub(
            const t_id& view_id, std::uint32_t sub_id, std::uint32_t client_id
        );
        void drop_view_on_delete_sub(const t_id& view_id);

        // `on_hosted_tables_update()`
        void create_on_hosted_tables_update_sub(Subscription sub);
        std::vector<Subscription> get_on_hosted_tables_update_sub();
        void remove_on_hosted_tables_update_sub(
            std::uint32_t sub_id, std::uint32_t client_id
        );

        void mark_table_dirty(const t_id& id);
        void mark_table_clean(const t_id& id);
        void mark_all_tables_clean();

        std::vector<std::pair<std::shared_ptr<Table>, const std::string>>
        get_dirty_tables();
        bool is_table_dirty(const t_id& id);
        void drop_client(std::uint32_t);

        std::uint32_t get_table_view_count(const t_id& table_id);
        void mark_table_deleted(
            const t_id& table_id, std::uint32_t client_id, std::uint32_t msg_id
        );
        bool is_table_deleted(const t_id& table_id);
        Subscription get_table_deleted_client(const t_id& table_id);

    protected:
        tsl::hopscotch_map<t_id, t_id> m_view_to_table;
        std::multimap<t_id, t_id> m_table_to_view;
        tsl::hopscotch_map<std::uint32_t, std::vector<t_id>> m_client_to_view;
        tsl::hopscotch_map<t_id, std::shared_ptr<Table>> m_tables;
        tsl::hopscotch_map<t_id, std::shared_ptr<ErasedView>> m_views;
        tsl::hopscotch_map<t_id, proto::TableMetadata> m_table_metadata;

        tsl::hopscotch_map<t_id, std::vector<Subscription>>
            m_view_on_update_subs;

        tsl::hopscotch_map<t_id, std::vector<Subscription>>
            m_view_on_delete_subs;

        tsl::hopscotch_map<t_id, std::vector<Subscription>>
            m_table_on_delete_subs;

        tsl::hopscotch_map<t_id, std::vector<Subscription>>
            m_view_on_remove_subs;

        std::vector<Subscription> m_on_hosted_tables_update_subs;

        tsl::hopscotch_set<t_id> m_dirty_tables;
        tsl::hopscotch_map<t_id, Subscription> m_deleted_tables;

#ifdef PSP_PARALLEL_FOR
        std::shared_mutex m_write_lock;
#endif
    };

    template <typename A>
    struct PERSPECTIVE_EXPORT ProtoServerResp {
        A data;
        std::uint32_t client_id;
    };

    class PERSPECTIVE_EXPORT ProtoServer {
    public:
        using Request = perspective::proto::Request;
        using Response = perspective::proto::Response;

        /**
         * @brief `identity` is a serialized `GetFeaturesResp` holding this
         * server's `version`, `server_name` and `server_metadata`, merged into
         * every `GetFeaturesResp`.
         */
        ProtoServer(bool realtime_mode, const std::string& identity) :
            m_realtime_mode(realtime_mode) {
            m_identity.ParseFromString(identity);
        }
        std::uint32_t new_session();
        void close_session(std::uint32_t);
        std::vector<ProtoServerResp<std::string>>
        handle_request(std::uint32_t client_id, const std::string_view& data);
        std::vector<ProtoServerResp<std::string>> poll();

        std::size_t residency_prepare();
        const char* residency_victim_fname(std::size_t i);
        void residency_commit();

    private:
        void handle_process_table(
            const Request& req,
            std::vector<ProtoServerResp<ProtoServer::Response>>& proto_resp
        );

        std::vector<ProtoServerResp<Response>>
        _handle_request(std::uint32_t client_id, Request&& req);

        /**
         * @brief A parsed `proto::ViewConfig`, shared by `TableMakeViewReq`
         * and `TableDescribeReq`.
         */
        struct BuiltViewConfig {
            std::shared_ptr<t_schema> schema;
            std::shared_ptr<t_view_config> config;
            std::uint32_t sides;
            bool is_unit_context;
        };

        BuiltViewConfig build_view_config(
            const std::shared_ptr<Table>& table, const proto::ViewConfig& cfg
        );

        std::vector<ProtoServerResp<Response>> _poll();

        void _process_table(
            std::shared_ptr<Table>& table,
            const ServerResources::t_id& table_id,
            std::vector<ProtoServerResp<Response>>& outs
        );

        /**
         * @brief Emit the `on_update` and `on_remove` responses owed by the
         * views of a table that just stepped, then step its derived tables.
         */
        void _notify_table(
            std::shared_ptr<Table>& table,
            const ServerResources::t_id& table_id,
            t_uindex port_id,
            std::vector<ProtoServerResp<Response>>& outs
        );

        /**
         * @brief The id of the non-derived table at the root of `table_id`'s
         * chain of derived tables.
         */
        ServerResources::t_id
        _root_table_id(const ServerResources::t_id& table_id);

        /**
         * @brief Push a notification to every `on_hosted_tables_update`
         * subscription.
         */
        void notify_hosted_tables_update(std::vector<ProtoServerResp<Response>>& outs
        );

        /**
         * @brief Create the read-only `Table` for a `from_view` request,
         * returning an error message on failure.
         */
        std::string make_derived_table(
            const proto::MakeTableReq& req,
            const ServerResources::t_id& table_id,
            bool has_identity_options,
            t_backing_store backing_store,
            std::vector<ProtoServerResp<Response>>& outs,
            std::shared_ptr<Table>& table
        );

        void _process_table_unchecked(
            std::shared_ptr<Table>& table,
            const ServerResources::t_id& table_id,
            std::vector<ProtoServerResp<Response>>& outs
        );

        static std::uint32_t m_client_id;
        bool m_realtime_mode;
        proto::GetFeaturesResp m_identity;
        std::atomic<std::chrono::high_resolution_clock::time_point>
            m_cpu_time_start;
        std::atomic<long long> m_cpu_time;
        ServerResources m_resources;
        JoinEngine m_join_engine;
        DerivedTableEngine m_derived_engine;
        t_computed_expression_parser m_computed_expression_parser;
    };

} // namespace server
} // namespace perspective
