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

#include <perspective/first.h>
#include <perspective/residency.h>
#include <perspective/storage.h>
#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <vector>

namespace perspective {

std::atomic<std::uint64_t> g_residency_tick = 0;

t_residency_manager&
t_residency_manager::inst() {
    static t_residency_manager s_inst;
    return s_inst;
}

void
t_residency_manager::register_store(t_lstore* store) {
    std::lock_guard<std::mutex> lk(m_mutex);
    m_stores.insert(store);
}

void
t_residency_manager::unregister_store(t_lstore* store) {
    std::lock_guard<std::mutex> lk(m_mutex);
    m_stores.erase(store);
    std::replace(
        m_pending.begin(),
        m_pending.end(),
        store,
        static_cast<t_lstore*>(nullptr)
    );
}

// Default residency budget (bytes) for WASM when `PSP_MEMORY_BUDGET` is unset.
// A browser has no environment, so this is what caps resident disk-backed
// column buffers there — without a budget, residency is inert, on-disk columns
// never evict to OPFS, and the heap can grow past the 2GB signed-pointer
// ceiling. A Node host forwards its environment through WASI, so the variable
// overrides this exactly as it does natively. Tunable via
// `-DPSP_WASM_MEMORY_BUDGET=...`.
#ifndef PSP_WASM_MEMORY_BUDGET
#define PSP_WASM_MEMORY_BUDGET (1024ull * 1024ull * 1024ull) // 1 GiB
#endif

std::size_t
t_residency_manager::configured_budget() {
    const char* budget_env = std::getenv("PSP_MEMORY_BUDGET");
    if (budget_env != nullptr) {
        return static_cast<std::size_t>(
            std::strtoull(budget_env, nullptr, 10)
        );
    }

#ifdef PSP_ENABLE_WASM
    return static_cast<std::size_t>(PSP_WASM_MEMORY_BUDGET);
#else
    return 0;
#endif
}

void
t_residency_manager::note_resident(std::int64_t delta) {
    m_resident_bytes += delta;
}

t_request_scope
t_residency_manager::enter_request() {
#ifdef PSP_PARALLEL_FOR
    return t_request_scope(m_gate);
#else
    return t_request_scope();
#endif
}

std::size_t
t_residency_manager::prepare() {
    m_budget = configured_budget();
    std::lock_guard<std::mutex> lk(m_mutex);
    m_pending.clear();
    m_pending_fnames.clear();

    if (m_budget == 0) {
        return 0;
    }

    g_residency_tick = ++m_tick;
    std::size_t resident = 0;
    std::vector<t_lstore*> candidates;
    candidates.reserve(m_stores.size());
    for (auto* store : m_stores) {
        if (store->is_resident()) {
            resident += store->capacity();
            candidates.push_back(store);
        }
    }

    if (resident <= m_budget) {
        return 0;
    }

    std::sort(
        candidates.begin(),
        candidates.end(),
        [](const t_lstore* a, const t_lstore* b) {
            return a->residency_tick() < b->residency_tick();
        }
    );

    // Select victims to bring under budget, but do NOT evict yet — the JS driver
    // must open each victim's OPFS handle before `commit()` can flush it.
    for (auto* store : candidates) {
        if (resident <= m_budget) {
            break;
        }

        resident -= store->capacity();
        m_pending.push_back(store);
        m_pending_fnames.push_back(store->get_fname());
    }

    return m_pending.size();
}

const char*
t_residency_manager::victim_fname(std::size_t i) const {
    if (i >= m_pending_fnames.size()) {
        return "";
    }
    return m_pending_fnames[i].c_str();
}

void
t_residency_manager::commit() {
    std::size_t n = 0;
    {
        std::lock_guard<std::mutex> lk(m_mutex);
        for (auto* store : m_pending) {
            if (store != nullptr) {
                store->evict();
                ++m_evictions;
            }
        }

        n = m_pending.size();
        m_pending.clear();
        m_pending_fnames.clear();
    }

    if (n == 0) {
        return;
    }
}

void
t_residency_manager::safepoint() {
    const auto budget = configured_budget();
    if (budget == 0) {
        return;
    }

    if (m_resident_bytes.load() <= static_cast<std::int64_t>(budget)) {
        g_residency_tick = ++m_tick;
        return;
    }

#ifdef PSP_PARALLEL_FOR
    std::unique_lock<std::shared_mutex> gate(m_gate);
#endif
    prepare();
    commit();
}

} // namespace perspective
