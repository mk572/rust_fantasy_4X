# Headless AI Performance and Unit Lookup Optimization

## Status

Proposal and investigation plan. This document does not prescribe a broad ECS rewrite or assume that unit lookup is the dominant cost in complete games. Measure representative headless games first, then implement the smallest changes supported by the measurements.

**Proposal A is done (task 901, 5 December 2026):** `World::occupancy`, see `docs/ecs-structure.md` 3.13. The benchmark plan below was not needed as new work: `scripts/perf_guard.py` (bench snapshots and timing), `soak --every` and `sample` (`docs/KNOWLEDGE.md`, "Speed and caches") already do it. A profile of the 5-wizard bench snapshot found `units_at` at 3% of a late soak and the city economy at 55%: that is task 902, done (216 to 88 ms a turn; `docs/ecs-structure.md` 3.14, `docs/KNOWLEDGE.md` "Where a late soak spends its time"). Proposals B and C wait for a profile that points at them; what is left of a late soak is task 903.

## Goals

- Reduce the cost of repeated unit and entity lookups in simulation and AI code.
- Make performance measurable without starting the client or rendering frames.
- Preserve a single authoritative representation of unit state.
- Keep ownership, physical location, and strategic AI assignments as distinct concerns.
- Avoid caches whose invalidation cost and correctness risk exceed their measured benefit.

The primary target is throughput in complete AI-only games: elapsed time per simulated turn/round and total wall-clock time to complete a fixed game.

## Current architecture and findings

The following observations are based on the current source layout:

| Concern | Current representation | Notes |
| --- | --- | --- |
| Unit state | Individual entities in the `hecs::World` | Components remain authoritative. |
| Unit position | `Position` component on each unit | Position is queried from ECS. |
| Units at a position | `UnitView::units_at` in `crates/f4x-core/src/unit/mod.rs` | Queries all `(&Unit, &Position)`, filters by exact position, collects a new vector, then sorts by serial. |
| Units owned by a player | `ArmyLedger` attached to the player entity | `living: BTreeMap<Serial, hecs::Entity>`; player enumeration does not scan every unit. |
| Player unit count | `ArmyLedger::len` | Constant-time map length. |
| AI roles/tasks | Per-player task/role data in the army ledger, exposed through player task accessors and consumed by `f4x-ai` | Strategic assignment is separate from physical occupancy. |
| Map spatial data | Dense map layers | A spatial unit index can follow the same dense-coordinate approach without turning map squares into ECS entities. |

Relevant implementation locations:

- `crates/f4x-core/src/unit/mod.rs`: `units_at`, `all_units`, `player_units`, `player_unit_count`.
- `crates/f4x-core/src/unit/ledger.rs`: `ArmyLedger`, enlist/strike/transfer bookkeeping.
- `crates/f4x-core/src/unit/movement.rs`: `army_at`, `hostile_at`, movement and occupancy checks.
- `crates/f4x-ai/src/dispatch.rs`: repeated candidate/soldier enumeration and filtering.
- `crates/f4x-tools/src/queries.rs`: existing small query timing harness.
- `docs/ecs-structure.md`: ECS and army-ledger design notes.

### Complexity of current unit queries

Let:

- `U` = total units in the world.
- `P` = units belonging to one player.
- `S` = units on the requested square.

Current behavior:

| Operation | Approximate cost | Allocation/sorting |
| --- | --- | --- |
| `units_at(pos)` | `O(U + S log S)` | Allocates a vector and sorts matching entities. |
| `player_units(player)` | `O(P)` | Collects the ledger iterator into a vector; ledger order is already serial order. |
| `player_unit_count(player)` | `O(1)` | No unit list allocation. |
| `all_units()` | `O(U log U)` | Collects all units and sorts by serial. |
| Direct component access for a known entity | ECS lookup | No world-wide position scan. |

The main issue with `units_at` is the scan, not necessarily the sort: even an empty-square query examines the unit query. This is a concrete optimization candidate, but its impact on full AI games still needs measurement.

## Proposal A: spatial unit index

Add a position-to-unit index alongside the existing ECS and army ledger.

Conceptually:

```rust
struct UnitSpatialIndex {
    // One bucket for each valid map position on both planes.
    squares: Vec<Vec<hecs::Entity>>,
}
```

The exact representation should be selected after checking map dimensions, allocation behavior, stack limits, and movement frequency. A dense vector of buckets is a straightforward first implementation for a bounded rectangular map. A compact flat list with per-square ranges, small-vector buckets, or another representation may be worth benchmarking if allocation or cache locality becomes significant.

Flatten coordinates using a checked, explicit plane index:

```text
index = plane_index * (width * height) + y * width + x
```

Do not rely on an enum's incidental discriminant as the plane index. Validate coordinates and dimensions at the boundary; account for maps whose dimensions can vary between games.

A lookup then visits only the bucket for that square:

```text
O(1 + S)
```

This is an expected lookup cost, excluding any ordering requirement. If callers require stable serial order, maintain bucket order during updates or sort only where required. Do not pay for sorting on every lookup if most consumers do not need it.

### Index ownership

The spatial index should belong to the physical world/simulation state in `f4x-core`, not to an individual player's `ArmyLedger`.

These structures answer different questions:

- ECS: what is this unit and what is its state?
- Army ledger: which units belong to this player, and what are their standing orders/tasks?
- Spatial index: which units currently occupy this position?

This separation is compatible with the planned distinction between the physical world and the master/game time axis.

### Required maintenance points

The index must remain consistent whenever a unit:

1. Is spawned or loaded into the world.
2. Changes position through ordinary movement.
3. Teleports, uses a gate, or otherwise changes position through a nonstandard movement path.
4. Is destroyed, disbanded, or otherwise removed.
5. Is temporarily removed from the map for a battle or another special state, if that state changes whether it should count as occupying a map square.
6. Is transferred between owners (ownership changes should not change spatial occupancy unless the operation also changes position).

Audit every write to the `Position` component, not just the primary movement function. Centralizing position changes behind one core operation is preferable if the existing code has multiple mutation paths.

The index should store entity handles only; it must not duplicate mutable unit state. Resolve an entity through ECS when component data is needed.

### Correctness invariants and tests

Add tests that compare the index with a slow reference query over the ECS. Cover:

- Empty positions.
- One unit and multiple units on a square.
- Both planes, including tower/mirror behavior where applicable.
- Movement between squares and between planes.
- Teleportation and other special movement paths.
- Spawn, destruction, disbanding, and loading.
- Ownership transfer without accidental loss or duplication.
- Map dimensions and boundary coordinates.
- Deterministic ordering for APIs that promise stable order.
- Rebuilding the index from ECS state and comparing it with the maintained index.

A debug/test-only consistency checker is useful during rollout. Prefer a single rebuild routine that can also be used after loading, rather than maintaining subtly different reconstruction logic.

## Proposal B: serial-to-entity lookup

Investigate the cost and call frequency of looking up an entity by `Serial`.

The army ledger already stores `Serial -> Entity` in a `BTreeMap` for each player. For owned units, this may be sufficient and gives logarithmic lookup without scanning the ECS. However, serials may be used for entity categories beyond ordinary owned units, so first identify all lookup semantics and callers.

Possible approaches, in order of simplicity:

1. Use the owning player's ledger when the owner is known.
2. Add a world-level serial index only if profiling shows that cross-category/global lookup is frequent and expensive.
3. Keep exceptional entity categories and lifecycle behavior explicit; do not assume every serial refers to a living unit.

Any global index must be updated on spawn, removal, loading, and any operation that changes serial identity. Test uniqueness and stale-handle behavior.

## Proposal C: profile AI enumeration and planning

The player ledger already makes owned-unit enumeration proportional to that player's army. The next question is how often AI code repeats the same enumeration and filtering.

For example, `crates/f4x-ai/src/dispatch.rs` contains soldier selection that starts from a player's units and filters by fighter status, position, recovery/rest needs, and assigned role. Determine whether multiple jobs independently rebuild equivalent candidate lists during one AI turn.

Measure before introducing caches. Candidate-list caching is only attractive if:
- the same derived list is consumed repeatedly within a well-defined planning phase;
- all state changes that invalidate it are known;
- the cache lifetime is short and explicit; and
- the measured savings exceed the cost and complexity of maintaining it.

Pathfinding is another high-priority area to measure. Count searches as well as elapsed time, and record search dimensions/expansions where practical. A faster occupancy lookup may help pathfinding indirectly, but it does not replace profiling the pathfinder itself.

Other candidates include repeated effective-stat calculations, map/site analysis, and temporary collection allocation in AI planning.

## Benchmark plan: headless complete games

The existing `crates/f4x-tools/src/queries.rs` measures selected world queries (including `all_units`, `units_at`, and `player_units`). Keep that microbenchmark useful, but add a separate benchmark for complete simulation workloads.

### Workloads

Use fixed seeds and fixed configurations so runs are comparable:

- Small, medium, and large maps.
- Different wizard/player counts.
- Early, middle, and late game states.
- Games with few units and games with many units/stacks.
- At least one long-running AI-vs-AI game that exercises strategic planning and movement.
- Where possible, save representative states and benchmark repeated turns from those states.

The benchmark must not create a client, render frames, or include UI work. Keep setup/loading time separate from simulation time.

### Measurements

Record at least:

- Wall-clock time per AI turn and per complete round.
- Total wall-clock time and simulated rounds to a defined stopping condition.
- Number of units and cities at each sample point.
- Time by major subsystem/job, where instrumentation can be added without distorting results.
- Number of calls to `units_at`, `all_units`, `player_units`, and serial/entity lookup.
- Number of pathfinding calls and, if practical, nodes/cells expanded.
- Allocation counts or allocated bytes if a suitable profiling setup is available.

Use a release build and multiple repetitions. Report median and spread, not just the fastest run. Keep seeds, configuration, compiler profile, and machine details with the results.

### Profiling tools

Use a sampling profiler (for example, `cargo flamegraph`/ `perf` where supported) on representative release-mode runs. Use targeted timers/counters for AI jobs and query counts. Avoid relying only on microbenchmarks: a faster isolated query may have negligible impact on complete games.

## Suggested implementation sequence

1. **Establish a baseline.** Add or document reproducible headless AI workloads and collect complete-game timings and profiles.
2. **Instrument query frequency.** Count hot unit/entity lookup calls and pathfinding work in representative games.
3. **Implement the spatial index.** Preserve the public query behavior initially; add consistency checks and lifecycle tests.
4. **Compare results.** Re-run identical workloads and report lookup-level and whole-game changes, including memory overhead.
5. **Address serial lookup.** Reuse the army ledger where appropriate; add a global index only if justified.
6. **Optimize repeated AI work.** Use profiles to choose between reducing repeated enumeration, caching within a planning phase, pathfinding improvements, or stat calculation changes.
7. **Keep regressions visible.** Add a lightweight benchmark or performance smoke test where stable enough for CI; keep noisy full-game benchmarks as a manual/release benchmark if CI variance is too high.

## Acceptance criteria

- A reproducible headless AI benchmark exists and documents how to run it.
- Baseline timings and workload parameters are recorded before optimization.
- The spatial index has tests for every position-changing/lifecycle path and a consistency check against ECS state.
- Existing unit lookup semantics, including stable ordering where promised and tower/mirror behavior, are preserved.
- Benchmarks report both isolated lookup changes and complete-game impact.
- No speculative cache or broad ECS rewrite is introduced without profiling evidence.

## Non-goals

- Replacing `hecs`.
- Turning map squares into ECS entities.
- Moving all unit state out of ECS.
- Combining the army ledger and spatial index into one structure.
- Optimizing client rendering as part of the headless AI effort.
- Claiming a particular subsystem is the dominant bottleneck before profiling.

## Summary

The current `units_at(pos)` implementation is a clear linear scan across the unit query, so a spatial index is a strong candidate. The per-player `ArmyLedger` already avoids the equivalent scan for player-owned unit enumeration and should be retained. The next highest-value step is a reproducible headless full-game benchmark, because pathfinding, repeated AI planning, and derived-stat work may outweigh unit lookup in end-to-end runtime.
