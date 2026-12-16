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

#include <functional>
#include <memory>
#include <optional>
#include <utility>

#ifdef PSP_PARALLEL_FOR
#include <mutex>
#include <shared_mutex>
#endif

namespace perspective::server {

/**
 * @brief The locks shared by a root `Table` and every `Table` derived from its
 * `View`s.
 */
class t_table_group {
public:
    t_table_group() = default;
    t_table_group(const t_table_group&) = delete;
    t_table_group& operator=(const t_table_group&) = delete;

private:
    friend class t_read_guard;
    friend class t_write_guard;
    friend class t_ingest_guard;

#ifdef PSP_PARALLEL_FOR
    std::mutex m_ingest;
    std::shared_mutex m_state;
#endif
};

using t_table_group_ptr = std::shared_ptr<t_table_group>;

/**
 * @brief Proof that a `t_table_group`'s state is locked, for reading at least.
 */
class t_group_guard {
public:
    t_group_guard(const t_group_guard&) = delete;
    t_group_guard& operator=(const t_group_guard&) = delete;

    const t_table_group_ptr&
    group() const {
        return m_group;
    }

protected:
    explicit t_group_guard(const t_table_group_ptr& group) : m_group(group) {}
    ~t_group_guard() = default;

    t_table_group_ptr m_group;
};

/**
 * @brief Locks a group's state for reading.
 */
class t_read_guard final : public t_group_guard {
public:
    explicit t_read_guard(t_table_group_ptr&&) = delete;
    explicit t_read_guard(const t_table_group_ptr& group) :
        t_group_guard(group)
#ifdef PSP_PARALLEL_FOR
        ,
        m_lock(group->m_state)
#endif
    {
    }

private:
#ifdef PSP_PARALLEL_FOR
    std::shared_lock<std::shared_mutex> m_lock;
#endif
};

/**
 * @brief Locks a group's state for writing.
 */
class t_write_guard final : public t_group_guard {
public:
    explicit t_write_guard(t_table_group_ptr&&) = delete;
    explicit t_write_guard(const t_table_group_ptr& group) :
        t_group_guard(group)
#ifdef PSP_PARALLEL_FOR
        ,
        m_lock(group->m_state)
#endif
    {
    }

private:
#ifdef PSP_PARALLEL_FOR
    std::unique_lock<std::shared_mutex> m_lock;
#endif
};

/**
 * @brief Serializes the decoding of updates to a group, without locking its
 * state.
 */
class t_ingest_guard final {
public:
    explicit t_ingest_guard(t_table_group_ptr&&) = delete;
    explicit t_ingest_guard(const t_table_group_ptr& group) :
        m_group(group)
#ifdef PSP_PARALLEL_FOR
        ,
        m_lock(group->m_ingest)
#endif
    {
    }

    t_ingest_guard(const t_ingest_guard&) = delete;
    t_ingest_guard& operator=(const t_ingest_guard&) = delete;

    const t_table_group_ptr&
    group() const {
        return m_group;
    }

private:
    t_table_group_ptr m_group;
#ifdef PSP_PARALLEL_FOR
    std::unique_lock<std::mutex> m_lock;
#endif
};

/**
 * @brief Locks a join's two source groups for reading and its own for writing,
 * in address order so that overlapping joins cannot deadlock.
 */
class t_join_guard final {
public:
    t_join_guard(
        const t_table_group_ptr& left,
        const t_table_group_ptr& right,
        const t_table_group_ptr& join
    ) {
        const std::less<const t_table_group*> before;
        const bool left_first = before(left.get(), right.get());
        const auto& first = left_first ? left : right;
        auto& first_guard = left_first ? m_left : m_right;
        const auto& second = left_first ? right : left;
        auto& second_guard = left_first ? m_right : m_left;

        if (before(join.get(), first.get())) {
            m_join.emplace(join);
        }

        first_guard.emplace(first);
        if (!m_join && before(join.get(), second.get())) {
            m_join.emplace(join);
        }

        if (left != right) {
            second_guard.emplace(second);
        }

        if (!m_join) {
            m_join.emplace(join);
        }
    }

    const t_group_guard&
    left() const {
        return m_left ? *m_left : *m_right;
    }

    const t_group_guard&
    right() const {
        return *m_right;
    }

    t_write_guard&
    join() {
        return *m_join;
    }

private:
    std::optional<t_read_guard> m_left;
    std::optional<t_read_guard> m_right;
    std::optional<t_write_guard> m_join;
};

} // namespace perspective::server
