# Issue 1 repair: focused source audit

**Historical document. This is an audit of commit `3e95c73`, the pre-repair tree, and every
number in it is that commit's.** It is not a description of the current tree and must not be
read as one: the test count, the `cargo fmt` result, the missing S4 row and the disconnected
reasoning modules were all addressed by the repair. Kept because it is the record of what the
repair started from. Current state: `docs/REPAIR_STATUS.md`, `docs/VERDICTS.md`,
`docs/TEST_AND_BENCHMARK_REPORT.md`.

Commit audited: `3e95c73` (the public review baseline `609f1a5` is this tree plus a
README rewrite). Every number below was produced in this environment on this commit.

## 1. Build, test, lint, format, benchmark

| Check | Command | Result |
|---|---|---|
| Build | `cargo build --release` | passes |
| Tests | `cargo test --release` | **212 pass, 0 fail** (190 lib, 3 + 7 + 6 + 5 + 1 integration) |
| Clippy | `cargo clippy --release --all-targets` | 0 errors, 35 warnings |
| Format | `cargo fmt --check` | **fails** (diffs in `src/config.rs` and others) |
| Benchmark | `issue1 benchmark-all --both-conditions` | 5 scenarios x 2 conditions run; **S4 absent**; S6 fails in both |

Baseline metrics, benchmark config, one run per cell (see
`artifacts/benchmark_audit/benchmark.json`). **Run: pre-repair, commit `3e95c73`. Split: dev,
one seed per scenario. Condition: as named per row. S4 is absent because it was not in the
suite at this commit.**

| Scenario | Condition | Check | Motion-grouping F1 | Merge-everything F1 | Over-seg F1 | Total ms | Peak RSS |
|---|---|---|---|---|---|---|---|
| S1 | shared | pass (unresolved) | 0.471 | 0.680 | 0.000 | 2148 | 23.8 MB |
| S2 | shared | pass | 0.364 | 0.626 | 0.000 | 2191 | 23.8 MB |
| S3 | shared | pass | 0.371 | 0.661 | 0.000 | 2207 | 23.8 MB |
| S5 | shared | pass | 0.356 | 1.000 | 0.000 | 2194 | 23.8 MB |
| S6 | shared | **fail** | 0.266 | 0.474 | 0.000 | 2273 | 23.8 MB |
| S1 | differential | pass (unresolved) | 0.471 | 0.680 | 0.000 | 2170 | 23.8 MB |
| S2 | differential | pass | 0.349 | 0.611 | 0.000 | 2157 | 23.8 MB |
| S3 | differential | pass | 0.432 | 0.674 | 0.000 | 2177 | 23.8 MB |
| S5 | differential | pass | 0.376 | 1.000 | 0.000 | 2190 | 23.8 MB |
| S6 | differential | **fail** | 0.409 | 0.465 | 0.000 | 2175 | 23.8 MB |

The implemented grouping is below merge-everything on every scenario in both
conditions. That is the baseline this repair has to beat.

## 2. What is actually wired into the normal pipeline

`run()` in `src/pipeline/runner.rs` is the normal pipeline. Counted references from
that file:

| Module | References from runner | Status |
|---|---|---|
| `vision` (SLIC, features, LK, dense flow) | 5 | wired |
| `geometry` (image transforms, pose) | 2 | wired |
| `motion` (ego-motion, residual, change energy) | 9 | wired |
| `tracking` (assignment, track state, occlusion) | 5 | wired |
| `regions` (proposal, descriptor, adjacency) | 3 | wired |
| `graph` (lagged association, degree caps) | 1 | wired |
| `units` (unit analysis) | 2 | wired (S1 verdict only) |
| `relations` (8 families, checks) | **0** | **disconnected** — CLI only |
| `hierarchy` (MDL, beam search, ambiguity) | **0** | **disconnected** — CLI only |
| `factors` (PDHG factor solver) | **0** | **disconnected** — CLI only, and it uses `SpatialGroups::singleton` instead of the adjacency structure |

`WindowSnapshot.factor` exists but is hard-coded to `None` in the runner
(`runner.rs:693`), so no factor result ever reaches a snapshot from the normal path.

Consequence: the pipeline that a user runs with `run` produces regions, tracks,
change energy and a graph, and one S1-only unit verdict. Relations, hierarchy and
factors — the parts that do the physical reasoning — are only reachable through
separate check commands. A module that is not invoked cannot be counted as an Issue 1
capability.

## 3. Root causes to address

**R1. Distance/tolerance convention (section 3.1).**
`src/units/mod.rs:523` now compares a squared distance against a squared tolerance,
which is consistent, but the convention was mixed earlier and the audit found the
same class of risk elsewhere: `units/mod.rs:549` compares a Euclidean magnitude
against a linear tolerance (consistent), `motion/ego_motion.rs:350` uses `hypot`
against a linear threshold (consistent). The defect is not only the one expression:
there is no single distance helper, so every comparison can drift again. Fix: one
documented distance/tolerance API with unit tests at the tolerance boundary, zero and
extreme tolerances, and all call sites migrated to it.

**R2. Scenario dispatch (section 3.2).**
`benchmark-all` iterates `["s1","s2","s3","s5","s6"]` — S4 is missing — and both
`"s5"` and `"s6"` map to `&cfg.scenario_s2`, so those scenarios render with S2's
parameters. The check dispatch falls through to `check_s2` for S5, so S5 reports an
articulated-structure verdict it was never designed to test. Fix: an explicit
`Scenario` type that owns its renderer, config, check and identifier, with a test
that asserts each identifier reaches its own generator and checker, and no generic
fallback.

**R3. S4 identity validation (section 3.3).**
`check_s4` asserts that some track exists in the first third and the last third and
that an occlusion was reported. The surviving track can be background, so the check
does not establish that the same entity was recovered. Fix: evaluator-side
identity-aware reappearance scoring using ground-truth masks (identity recovery,
false matches, switches, fragmentation, reappearance latency), with inference never
receiving the identity.

**R4. Disconnected reasoning components (section 3.4).**
Relations, hierarchy and factors are CLI-only; factors additionally uses singleton
spatial groups and never reaches a snapshot. Fix: give each an explicit place in the
pipeline with an input and output contract, derive factor groups from the real
adjacency graph, put relations/hierarchy/factor results into the snapshot, and add a
test proving the output of each reaches the next stage. Anything still experimental
gets labelled as such and is not counted as a capability.

**R5. Discovery is motion-clustering, not physical organisation (sections 4-5).**
The grouping stage clusters regions by mean residual motion, and the merge stage
stops after one merge because its data term is an offset series that independent
dynamics explains just as well. There is no persistent trajectory representation, no
multi-signal evidence, and no hierarchical parent/part structure. This is why the
implemented grouping loses to merge-everything. Fix: long-term trajectories, a
multi-signal pairwise evidence record, hierarchical hypotheses with competing
partitions, and an objective that reads residual-change evidence rather than offsets.

**R6. Factor solver absorbs everything into F (section 6).**
All 90 synthetic cases return unresolved with `faF = 1.000`; the objective prefers F
for smooth shared change and cannot separate a compact local step. Fix per section
6.2-6.3: absolute per-entity responses with a shared latent, entity-specific response
gains and delays, structured local-event penalties, and held-out validation against
an independent-motion alternative.

**R7. Evaluation cannot show the distinction (section 8).**
One seed per scenario, one variation each, no held-out split, no ARI/VI, no
calibration, no abstention quality, no ablation, and a check for S4 that does not
test identity. Fix: multiple seeds and variations, dev/validation/final splits,
the metric set in section 8.5, and per-scenario reporting.

## 4. Order of work

1. R1 and R2 (mechanical, unblocks trustworthy measurement).
2. R4 (wire the reasoning components so the pipeline is the system under test).
3. R5 (the central scientific repair).
4. R6 (factor formulation).
5. R3 and R7 (identity evaluation and the full metric set).
6. Final report with per-capability GO/NO-GO.
