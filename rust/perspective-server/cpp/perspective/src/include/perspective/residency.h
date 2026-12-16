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
#include <perspective/first.h>
#include <perspective/exports.h>
#include <perspective/raw_types.h>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <mutex>
#include <string>
#include <unordered_set>
#include <vector>

#ifdef PSP_PARALLEL_FOR
#include <shared_mutex>
#endif

namespace perspective {

class t_lstore;

// The LRU clock read by `t_lstore::ensure_resident()`, a global so that it is
// read with no indirection. Owned/updated by `t_residency_manager`.
PERSPECTIVE_EXPORT extern std::atomic<std::uint64_t> g_residency_tick;

/**
 * @brief Proof that no column buffer will be evicted while it is alive.
 */
class [[nodiscard]] t_request_scope {
#ifdef PSP_PARALLEL_FOR
public:
    explicit t_request_scope(std::shared_mutex& gate) : m_lock(gate) {}

private:
    std::shared_lock<std::shared_mutex> m_lock;
#endif
};

/**
 * @brief Bounds the resident (in linear-memory) footprint of `BACKING_STORE_DISK`
 * column buffers, evicting the coldest ones to their backing files when over a
 * configured byte budget and transparently restoring them on next access.
 *
 * This is what turns on-disk backing into actual *memory relief* on WASM, where
 * there is no demand paging: an evicted store's `m_base` buffer is freed (its
 * data flushed to the backing file) and re-read on demand. Eviction runs only at
 * request *safepoints* (between requests, when no live raw column pointer
 * exists — see the safepoint audit), and restoration is lazy via
 * `ensure_resident()` on every `t_lstore` data accessor.
 *
 * Configured by the `PSP_MEMORY_BUDGET` environment variable in bytes (`0`
 * disables), re-read at each safepoint, with WASM falling back to the
 * compile-time `PSP_WASM_MEMORY_BUDGET` (1 GiB) when it is unset.
 */
class PERSPECTIVE_EXPORT t_residency_manager {
public:
    static t_residency_manager& inst();

    // Disk-backed stores register on `init()` and unregister on destruction.
    void register_store(t_lstore* store);
    void unregister_store(t_lstore* store);

    /**
     * @brief Hold off eviction for the duration of a request, or of anything
     * else which reads or destroys column buffers.
     */
    t_request_scope enter_request();

    std::size_t prepare();
    const char* victim_fname(std::size_t i) const;
    void commit();

    /**
     * @brief Evict down to the budget once every other request has finished,
     * which must not be called inside a `t_request_scope`.
     */
    void safepoint();

    /**
     * @brief Record that a store's resident size changed by `delta` bytes.
     */
    void note_resident(std::int64_t delta);

    std::size_t budget() const { return m_budget; }
    std::uint64_t evictions() const { return m_evictions; }
    std::uint64_t restores() const { return m_restores; }

    // Serializes lazy restores (which may occur from parallel-for workers within
    // a request) against each other and the safepoint eviction pass.
    std::mutex& mutex() { return m_mutex; }
    void note_restore() { ++m_restores; }

private:
    t_residency_manager() = default;
    static std::size_t configured_budget();

    std::atomic<std::int64_t> m_resident_bytes = 0;
    std::atomic<std::size_t> m_budget = 0;
    std::atomic<std::uint64_t> m_tick = 0;
    std::uint64_t m_evictions = 0;
    std::uint64_t m_restores = 0;
    std::unordered_set<t_lstore*> m_stores;
    std::vector<t_lstore*> m_pending;
    std::vector<std::string> m_pending_fnames;
    std::mutex m_mutex;
#ifdef PSP_PARALLEL_FOR
    std::shared_mutex m_gate;
#endif
};

} // namespace perspective
