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

#include <memory>
#include <utility>

#ifdef PSP_PARALLEL_FOR
#include <mutex>
#include <shared_mutex>
#endif

namespace perspective {

/**
 * @brief A value which can only be reached while holding its reader/writer
 * lock.
 */
template <typename T>
class t_guarded {
public:
    class t_read {
    public:
        const T*
        operator->() const {
            return m_value;
        }

        const T&
        operator*() const {
            return *m_value;
        }

    private:
        friend class t_guarded;

#ifdef PSP_PARALLEL_FOR
        explicit t_read(const t_guarded& owner) :
            m_lock(owner.m_mutex),
            m_value(&owner.m_value) {}

        std::shared_lock<std::shared_mutex> m_lock;
#else
        explicit t_read(const t_guarded& owner) : m_value(&owner.m_value) {}
#endif
        const T* m_value;
    };

    class t_write {
    public:
        T*
        operator->() const {
            return m_value;
        }

        T&
        operator*() const {
            return *m_value;
        }

    private:
        friend class t_guarded;

#ifdef PSP_PARALLEL_FOR
        explicit t_write(t_guarded& owner) :
            m_lock(owner.m_mutex),
            m_value(&owner.m_value) {}

        std::unique_lock<std::shared_mutex> m_lock;
#else
        explicit t_write(t_guarded& owner) : m_value(&owner.m_value) {}
#endif
        T* m_value;
    };

    [[nodiscard]]
    t_read
    read() const {
        return t_read(*this);
    }

    [[nodiscard]]
    t_write
    write() {
        return t_write(*this);
    }

private:
#ifdef PSP_PARALLEL_FOR
    mutable std::shared_mutex m_mutex;
#endif
    T m_value;
};

} // namespace perspective
