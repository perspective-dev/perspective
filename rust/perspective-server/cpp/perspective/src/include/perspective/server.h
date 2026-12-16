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
#include "perspective/guarded.h"
#include "perspective/join_engine.h"
#include "perspective/derived_source.h"
#include "perspective/raw_types.h"
#include "perspective/schema.h"
#include "perspective/table_group.h"
#include "perspective/view.h"
#include "perspective/view_config.h"
#include <atomic>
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
    };

    /**
     * @brief Decodes updates to a `Table`, which needs only its group's
     * `t_ingest_guard`.
     */
    class PERSPECTIVE_EXPORT t_decoder {
    public:
        explicit t_decoder(std::shared_ptr<Table> table) :
            m_table(std::move(table)) {}

        bool is_derived() const;
        std::unique_ptr<t_data_table>
        decode_update(const proto::MakeTableData& data) const;
        std::unique_ptr<t_data_table>
        decode_replace(const proto::MakeTableData& data) const;
        std::unique_ptr<t_data_table>
        decode_remove(const proto::MakeTableData& data) const;

    private:
        std::shared_ptr<Table> m_table;
    };

    /**
     * @brief ServerResources is a container for all the resources that the
     * server requires, resolving each one only for a guard on its group.
     */
    class PERSPECTIVE_EXPORT ServerResources {
    public:
        using t_id = std::string;

        /**
         * @brief Store a table that will be fully managed by the server,
         * returning whether `id` was free.
         *
         * @param table The table to store.
         * @param group The group whose locks guard `table`.
         */
        [[nodiscard]]
        bool host_table(
            const t_id& id,
            std::shared_ptr<Table> table,
            const t_table_group_ptr& group
        );
        void host_view(
            const t_write_guard& guard,
            const std::uint32_t& client_id,
            const t_id& id,
            const t_id& table_id,
            std::shared_ptr<ErasedView> view
        );

        /**
         * @brief The group guarding a table or view, which never changes.
         */
        t_table_group_ptr get_table_group(const t_id& id) const;
        t_table_group_ptr get_view_group(const t_id& view_id) const;

        /**
         * @brief The group guarding a table or view, or null if there is none.
         */
        t_table_group_ptr find_table_group(const t_id& id) const;
        t_table_group_ptr find_view_group(const t_id& view_id) const;

        std::shared_ptr<const Table>
        get_table(const t_group_guard& guard, const t_id& id) const;
        std::shared_ptr<Table>
        get_table(const t_write_guard& guard, const t_id& id) const;

        /**
         * @brief The table `id` if it is hosted in `guard`'s group, or null.
         */
        std::shared_ptr<const Table>
        find_table(const t_group_guard& guard, const t_id& id) const;
        std::shared_ptr<Table>
        find_table(const t_write_guard& guard, const t_id& id) const;

        /**
         * @brief The decoding half of table `id`.
         */
        t_decoder
        get_decoder(const t_ingest_guard& guard, const t_id& id) const;

        std::shared_ptr<const Table>
        get_table_for_view(const t_group_guard& guard, const t_id& view_id)
            const;
        t_id get_table_id_for_view(const t_id& view_id) const;
        std::vector<t_id> get_view_ids(const t_id& table_id) const;
        bool has_view(const t_id& id) const;
        bool has_table(const t_id& id) const;
        std::shared_ptr<const ErasedView>
        get_view(const t_group_guard& guard, const t_id& id) const;
        std::shared_ptr<ErasedView>
        get_view(const t_write_guard& guard, const t_id& id) const;
        std::vector<t_id> get_table_ids() const;

        /**
         * @brief Forget a view and its subscriptions, returning it so that it
         * is destroyed while `guard` is held but this container is not.
         */
        [[nodiscard]]
        std::shared_ptr<ErasedView> delete_view(
            const t_write_guard& guard,
            const std::uint32_t& client_id,
            const t_id& id
        );

        /**
         * @brief Forget a table, returning it so that it is destroyed while
         * this container is not held.
         */
        std::shared_ptr<Table> delete_table(const t_id& id);

        /**
         * @brief The metadata a table was created with, if any.
         */
        std::optional<proto::TableMetadata>
        get_table_metadata(const t_id& table_id) const;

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
        void fill_hosted_tables(proto::GetHostedTablesResp* resp, bool metadata)
            const;

        // `on_update()`
        void create_view_on_update_sub(const t_id& view_id, Subscription sub);
        std::vector<Subscription> get_view_on_update_sub(const t_id& view_id
        ) const;
        void remove_view_on_update_sub(
            const t_id& view_id, std::uint32_t sub_id, std::uint32_t client_id
        );

        // `Table::on_delete()`
        void create_table_on_delete_sub(const t_id& table_id, Subscription sub);
        std::vector<Subscription> get_table_on_delete_sub(const t_id& table_id
        ) const;
        void remove_table_on_delete_sub(
            const t_id& table_id, std::uint32_t sub_id, std::uint32_t client_id
        );

        // `View::on_remove()`
        void create_view_on_remove_sub(const t_id& view_id, Subscription sub);
        std::vector<Subscription> get_view_on_remove_sub(const t_id& view_id
        ) const;
        void remove_view_on_remove_sub(
            const t_id& view_id, std::uint32_t sub_id, std::uint32_t client_id
        );
        bool table_has_on_remove_subs(const t_id& table_id) const;

        // `View::on_delete()`
        void create_view_on_delete_sub(const t_id& view_id, Subscription sub);
        std::vector<Subscription> get_view_on_delete_sub(const t_id& view_id
        ) const;
        void remove_view_on_delete_sub(
            const t_id& view_id, std::uint32_t sub_id, std::uint32_t client_id
        );

        // `on_hosted_tables_update()`
        void create_on_hosted_tables_update_sub(Subscription sub);
        std::vector<Subscription> get_on_hosted_tables_update_sub() const;
        void remove_on_hosted_tables_update_sub(
            std::uint32_t sub_id, std::uint32_t client_id
        );

        /**
         * @brief Record that a table has committed updates which `poll()` has
         * yet to process.
         */
        void mark_table_dirty(const t_write_guard& guard, const t_id& id);
        void mark_table_clean(const t_write_guard& guard, const t_id& id);
        bool is_table_dirty(const t_id& id) const;
        std::vector<std::pair<t_id, t_table_group_ptr>>
        get_dirty_tables() const;

        std::vector<t_id> get_client_view_ids(std::uint32_t client_id) const;
        void drop_client_subs(std::uint32_t client_id);

        bool table_has_views(const t_id& table_id) const;
        void mark_table_deleted(
            const t_id& table_id, std::uint32_t client_id, std::uint32_t msg_id
        );

        /**
         * @brief The pending request to delete a table, once its last view is
         * gone.
         */
        std::optional<Subscription> get_ready_delete(const t_id& table_id
        ) const;

    protected:
        struct t_hosted_table {
            std::shared_ptr<Table> m_table;
            t_table_group_ptr m_group;
        };

        tsl::hopscotch_map<t_id, t_id> m_view_to_table;
        std::multimap<t_id, t_id> m_table_to_view;
        tsl::hopscotch_map<std::uint32_t, std::vector<t_id>> m_client_to_view;
        tsl::hopscotch_map<t_id, t_hosted_table> m_tables;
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
    };

    template <typename A>
    struct PERSPECTIVE_EXPORT ProtoServerResp {
        A data;
        std::uint32_t client_id;
    };

    /**
     * @brief Takes a serialized response for a client, returning whether it
     * did, and must neither block nor call back into the server.
     */
    struct t_response_sink {
        using t_enqueue =
            bool (*)(void*, std::uint32_t, const char*, std::size_t);

        t_enqueue m_enqueue = nullptr;
        void* m_context = nullptr;
    };

    /**
     * @brief Sends one call's responses, to the sink at once if it takes them,
     * or else in a batch when the call returns.
     */
    class PERSPECTIVE_EXPORT t_outbox {
    public:
        explicit t_outbox(const t_response_sink& sink) : m_sink(sink) {}

        void emit(std::uint32_t client_id, const proto::Response& resp);
        std::vector<ProtoServerResp<std::string>> take();

    private:
        t_response_sink m_sink;
        std::vector<ProtoServerResp<std::string>> m_batch;
    };

    /**
     * @brief The tables changed by a call, which owes their joins a step once
     * it has released every guard.
     */
    class t_changed_tables {
    public:
        t_changed_tables() = default;
        t_changed_tables(t_changed_tables&&) = default;
        t_changed_tables& operator=(t_changed_tables&&) = default;
        t_changed_tables(const t_changed_tables&) = delete;
        t_changed_tables& operator=(const t_changed_tables&) = delete;

        void insert(const ServerResources::t_id& id);

        const std::vector<ServerResources::t_id>&
        ids() const {
            return m_ids;
        }

    private:
        std::vector<ServerResources::t_id> m_ids;
    };

    /**
     * @brief When a `ProtoServer` applies the updates it has accepted.
     */
    enum t_update_mode : std::uint32_t {
        /**
         * In `poll()`, or before the next request which reads their table, so
         * that updates made between polls are applied as one.
         */
        UPDATE_ON_POLL_OR_READ = 0,
        /** Only in `poll()`. */
        UPDATE_ON_POLL = 1,
        /** Before the request which made them returns. */
        UPDATE_IMMEDIATELY = 2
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
        ProtoServer(t_update_mode update_mode, const std::string& identity) :
            m_update_mode(update_mode) {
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

        /**
         * @brief Set where responses are sent, before the first request.
         */
        void set_response_sink(const t_response_sink& sink);

    private:
        /**
         * @brief Run `f`, emitting an error response for `client_id` if it
         * throws.
         */
        template <typename F>
        static void report_errors(
            t_outbox& out,
            std::uint32_t client_id,
            std::uint32_t msg_id,
            const std::string& entity_id,
            F&& f
        );

        void _handle_request(
            std::uint32_t client_id,
            Request&& req,
            t_changed_tables& changed,
            t_outbox& out
        );

        void _handle_registry_request(
            std::uint32_t client_id, const Request& req, t_outbox& out
        );

        void _handle_read_request(
            const t_read_guard& guard,
            std::uint32_t client_id,
            const Request& req,
            t_outbox& out
        );

        void _handle_write_request(
            const t_write_guard& guard,
            std::uint32_t client_id,
            const Request& req,
            t_outbox& out
        );

        /**
         * @brief Handle a request whose table or view may already be deleted,
         * in which case `guard` is null.
         */
        void _handle_unchecked_request(
            const t_write_guard* guard,
            std::uint32_t client_id,
            const Request& req,
            t_outbox& out
        );

        void _handle_ingest_request(
            std::uint32_t client_id,
            const Request& req,
            t_changed_tables& changed,
            t_outbox& out
        );

        void _handle_make_table_request(
            std::uint32_t client_id,
            Request&& req,
            t_changed_tables& changed,
            t_outbox& out
        );

        void _handle_make_join_table_request(
            std::uint32_t client_id, const Request& req, t_outbox& out
        );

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

        static BuiltViewConfig build_view_config(
            const std::shared_ptr<Table>& table, const proto::ViewConfig& cfg
        );

        /**
         * @brief Process a table's committed updates and notify its views,
         * adding it and every derived table it steps to `changed`.
         */
        void flush(
            const t_write_guard& guard,
            const ServerResources::t_id& table_id,
            t_changed_tables& changed,
            t_outbox& out
        );

        /**
         * @brief Process the updates which `table_id` is still owed, if any.
         */
        void _flush_pending(
            const ServerResources::t_id& table_id,
            t_changed_tables& changed,
            t_outbox& out
        );

        /**
         * @brief Recompute every join downstream of `changed`, which must not
         * be called while holding any guard.
         */
        void step_joins(t_changed_tables&& changed, t_outbox& out);

        void _step_join(
            const ServerResources::t_id& join_id,
            t_join& join,
            t_changed_tables& changed,
            t_outbox& out
        );

        void _mark_changed(
            const t_write_guard& guard,
            const ServerResources::t_id& table_id,
            t_changed_tables& changed
        ) const;

        /**
         * @brief Emit the `on_update` and `on_remove` responses owed by the
         * views of a table that just stepped, then step its derived tables.
         */
        void _notify_table(
            const t_write_guard& guard,
            const std::shared_ptr<Table>& table,
            const ServerResources::t_id& table_id,
            t_uindex port_id,
            t_changed_tables& changed,
            t_outbox& out
        );

        /**
         * @brief The id of the non-derived table at the root of `table_id`'s
         * chain of derived tables.
         */
        ServerResources::t_id _root_table_id(
            const t_write_guard& guard, const ServerResources::t_id& table_id
        ) const;

        /**
         * @brief Push a notification to every `on_hosted_tables_update`
         * subscription.
         */
        void notify_hosted_tables_update(t_outbox& out) const;

        /**
         * @brief Create the read-only `Table` for a `from_view` request,
         * returning an error message on failure.
         */
        std::string make_derived_table(
            const t_write_guard& guard,
            const proto::MakeTableReq& req,
            bool has_identity_options,
            t_backing_store backing_store,
            t_changed_tables& changed,
            t_outbox& out,
            std::shared_ptr<Table>& table,
            std::shared_ptr<t_derived_source>& source
        );

        static std::atomic<std::uint32_t> m_client_id;
        t_update_mode m_update_mode;
        proto::GetFeaturesResp m_identity;
        std::atomic<std::chrono::high_resolution_clock::time_point>
            m_cpu_time_start;
        std::atomic<long long> m_cpu_time;
        t_response_sink m_sink;
        t_guarded<ServerResources> m_resources;
        t_guarded<JoinEngine> m_join_engine;
        t_guarded<DerivedTableEngine> m_derived_engine;
    };

} // namespace server
} // namespace perspective
