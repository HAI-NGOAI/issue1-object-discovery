# V2 requirements traceability (section 19.1)

One row per numbered requirement. `status` is `complete`, `partial` or `not implemented`.
A module or interface without executable behaviour is recorded as `not implemented`.

Artifacts are relative to `artifacts/`. `benchmark.json` means
`artifacts/benchmark_all/benchmark.json`; `s1_check.json` means
`artifacts/s1_check/s1_check.json`. Note that `artifacts/` is not present in this tree, so an
artifact path below is the name of a record, not a file you can open here. See
`docs/RECONCILIATION.md` N-3.

Splits: rows that quote a benchmark number quote the **pre-repair** run at commit `3e95c73`
unless the cell says otherwise; that run used one seed per scenario, and its S4 row is empty
because S4 was absent from the suite. The capability verdicts are the **final** split (seeds
207-261) and live in `docs/VERDICTS.md`. The two are never mixed in a row: each cell names its
run where a number appears.

## Recommendation

**NO-GO for Issue 1 acceptance.** (Unchanged. The reasoning below is the **pre-repair** version,
written at commit `3e95c73`; where it says "five of six scenarios" or "S4 now passes", it
describes that tree. The current reasoning and the current numbers are in `docs/VERDICTS.md`
and `docs/REPAIR_STATUS.md`.)

The pipeline runs end to end on five of six scenarios, keeps ambiguity instead of
forcing a winner, and every stage is configured, logged and reproducible. It still
fails the section 1.3 success definition on the substance:

1. **Unit discovery does not beat a trivial baseline.** The residual-agreement
   criterion, the appearance gate, the greedy multi-merge pass and incremental
   delta scoring are all implemented and measured. With the merge budget raised to
   400 the search still takes only 3 merges on S2 and 1 on S3, so the budget is not
   what limits it: the MDL code length stops paying after a few merges because a
   single SLIC region's independent motion explains its series about as well as a
   merge does. Region-merge F1 0.000 (S2) and 0.030 (S3) against merge-everything
   0.646 and 0.671. The boundary-normal criterion measures at most 0.024 uncertainty
   units of relative motion across any region boundary at the default smoothness and
   0.29 when sharpened, so the evidence it needs is absent from the scenes rather
   than mis-measured. The previous 32-merge figure came from allowing fluid-like and
   common-factor families to form units; those are aggregate explanations, not
   unit-forming claims, and merges are now restricted to the coupling families. On every scenario the
   implemented grouping scores a lower pairwise F1 than the merge-everything
   baseline (S1 0.357 vs 0.680, S2 0.222 vs 0.737, S3 0.392 vs 0.625, S5 0.435 vs
   1.000, S6 0.273 vs 0.421). Region merging across proposal boundaries, as built,
   does not fix it (F1 0.000, false-split 1.000).
2. **One scenario check fails for a structural reason.** S6 fails because the
   common-factor family cannot be separated from a constant offset in 2D centroid
   space. That is the same identifiability wall the factor solver reports from the
   other side: the section 6 objective prefers F for smooth shared changes and
   cannot separate a compact local step.
3. **No intervention evidence exists anywhere.** Sections 7, 8 and 11 are not
   implemented, so every joint-versus-contact and common-factor call must abstain.
   That is honest behaviour, but it means the system cannot yet demonstrate the
   distinctions section 1.3 asks for.
4. **S4 now passes**, after the scenes gained inside-object and background
   texture; before that the occlusion stage never fired.

What would move it toward GO: a region-merging criterion that uses the shared
residual motion across a shared boundary rather than the pair offset series (the
offset is predicted equally well by independent dynamics, so the MDL search has
nothing to gain from merging); then a factor objective that charges compact local
changes for their temporal support; then an intervention channel.

## Rows

| ID | Requirement | Implementation | Test | Result | Artifact | Status | Limitation |
|---|---|---|---|---|---|---|---|
| 3.1 | `FramePacket` information contract | `src/input/frame.rs` | `tests/input_contract.rs` | pass | `s1_check.json` | complete | — |
| 3.2 | `validate_frame_packet` checks | `src/input/validation.rs` | `tests/input_contract.rs` (11 malformed cases) | pass | — | complete | — |
| 3.3 | Learner/evaluator separation, leakage test | `src/evaluation/grouping.rs` reads GT; learner never does | `tests/identifiability.rs` | pass | — | partial | the leakage test scans the runtime input path, not the whole API schema as written |
| 4 | `DiscoverySnapshot` output contract | `src/pipeline/snapshot.rs` | `tests/gate1_pipeline.rs` | pass | `s1_check.json` | complete | the snapshot carries `units` (209), `trajectories` (214), `relations` (219), `hierarchy` (222) and `factor` (228), and `runner.rs:827-843` populates them on the final window when `output.attach_reasoning` is set. The earlier note that relations were CLI-only was true at `3e95c73` and is not true here. What is still missing is a per-capability parent/child metric, not the record |
| 5.1 | Ingestion and normalization | `src/input/*` | `tests/input_contract.rs` | pass | — | complete | — |
| 5.2 | SLIC proposals, adjacency, Potts alternative | `src/vision/oversegmentation.rs` | `src/vision/oversegmentation.rs` tests | pass | `s1_check.json` | complete | — |
| 5.2 | Merge/split across proposal boundaries | `src/units/merge.rs`, `motion::residual_flow::boundary_residuals`, incremental greedy pass in `hierarchy::beam_greedy_search` | `units::merge::tests`, `relation-check` | 3 merges of 335 candidates, 144 units; F1 0.000 on S2, 0.030 on S3 | `artifacts/rel_s2/region_merge.json` | partial | Merge evidence is the residual difference across each shared boundary, normal to it, computed on a dense field used for that statistic only. It has coverage (285 boundary records, 275 of 335 pairs agreeing) and finds almost nothing: max \|across_normal\|/uncertainty is 0.024 at the default smoothness and 0.29 sharpened, against a gate of 1.5. On these scenes there is no relative motion across region boundaries to detect, because the bodies share one global translation by construction. The merge budget does not bind (3 merges taken with 400 allowed) |
| 5.3 | Sparse features, LK, ego-motion ladder, residual flow | `src/vision/*`, `src/motion/*` | `src/motion/ego_motion.rs` tests | pass | `s1_check.json` | complete | — |
| 5.3 | Dense optical flow | `optical_flow::dense_horn_schunck` | `dense` unit tests | 140/140 regions measured | `artifacts/s1_check_dense/s1_check.json` | partial | raises coverage 12/140 to 140/140 but the cohort selector then finds no analysable cohort, so it is disabled by default (`flow.dense_step_px = 0`) |
| 5.4 | Region descriptors | `src/regions/descriptor.rs` | `tests/gate1_pipeline.rs` | pass | `s1_check.json` | partial | no depth/parallax term, visibility is an enum rather than an estimate |
| 5.5 | Tracking, association, split/merge, occlusion | `src/tracking/*` | `tests/gate2_tracking.rs` | pass | — | partial | no Kalman prediction (F, Q, K, Joseph) and no Mahalanobis motion term; association uses a fixed cost matrix |
| 5.6 | Change prediction and change energy | `src/motion/change_energy.rs` | `tests/gate2_tracking.rs` | pass | — | complete | W is a configured diagonal, not calibrated from development data |
| 5.7 | Lagged association graph with degree caps | `src/graph/mod.rs` | `tests/gate1_pipeline.rs` | pass | `s1_check.json` | complete | candidate-recall loss is logged but not measured against an uncapped graph |
| 6 | Common-factor solver (PDHG, objective, diagnostics) | `src/factors/*` | `factors::*` tests, `factor-bench` | unresolved on all 90 synthetic cases | `factor.json` | complete | the section 6 objective cannot separate a smooth shared component from a compact local step; measured, documented in `docs/FACTOR_SOLVER_DECISION.md` |
| 6.5 | Identifiability diagnostics on real pipeline data | `factors::diagnose_factor_identifiability` | — | not measured | — | partial | diagnostics run several extra solves and did not finish in 115 s on a 140x24 matrix; `--no-diagnostics` exists |
| 7 | Intervention design and statistics | — | — | — | — | not implemented | no actuator in the benchmark |
| 8 | Local sensitivity matrix `J` | — | — | — | — | not implemented | — |
| 9 | Eight relation families with held-out comparison | `src/relations/mod.rs` | `relations::tests` | pass | `artifacts/rel_s2/relation_check.json` | complete | loss is a normalised predictive error, not a likelihood, and is labelled as such |
| 9.7 | Model comparison with ambiguity preserved | `compare_relation_models` | `relations::tests::articulated_and_contact_are_reported_as_ambiguous` | pass | `relation_check.json` | complete | — |
| 10.1 | Hierarchy representation | `src/hierarchy/mod.rs` | `hierarchy::tests` | pass | `hierarchy.json` | partial | a partition with relation families, not the full part/whole graph of 10.1 |
| 10.2 | MDL code length | `encode_hierarchy`, `score_hierarchy` | `merging_is_only_taken_when_the_code_length_pays_for_it` | pass | `hierarchy.json` | complete | data term is a predictive residual code, declared as such |
| 10.3 | Bounded beam-greedy search | `beam_greedy_search` | `search_is_reported_as_approximate_with_a_complexity_estimate` | pass | `hierarchy.json` | complete | approximate; complexity estimate reported, never called optimal |
| 10.5 | Ambiguity sets with the missing observation named | `build_ambiguity_sets` | `ambiguity_set_names_the_missing_intervention_and_abstains` | pass | `hierarchy.json` | complete | every set abstains because no intervention exists |
| 11 | Active information-seeking | — | — | — | — | not implemented | — |
| 12 | Rust layout and API boundaries | `src/**` | — | — | — | complete | single package, no workspace split |
| 13 | Configuration and calibration | `configs/*.toml`, `Config::validate` | config tests | pass | — | partial | every threshold is configured and validated; the calibration protocol of 13.1 is not followed (no D_dev/D_val/D_final split) |
| 14.1 | S1 | `evaluation::scenarios::render_s1` | `scenarios` tests, `scenario-check` | pass, verdict unresolved | `s1_check.json` | complete | — |
| 14.1 | S2 articulated | `render_s2`, `check_s2` | `relation-check --scenario s2` | pass in both conditions | `artifacts/rel_s2/relation_check.json` | complete | — |
| 14.1 | Differential-motion control condition | `differential_motion` + `body_velocity_px_per_frame` in the scenario config | `benchmark-all --both-conditions`, `relation-check --differential` | pass; motion-grouping F1 0.367 -> 0.476 on S2 | `artifacts/benchmark_both/benchmark.json` | complete | The variant changes only the motion; scene, texture and ground truth are identical. It still does not beat merge-everything (0.476 vs 0.509) |
| 14.1 | S3 contact | `render_s3`, `check_s3` | `relation-check --scenario s3` | pass | `artifacts/rel_s3/relation_check.json` | complete | — |
| 14.1 | S4 occlusion and reappearance | `render_s4`, identity-aware reappearance scorer | `relation-check --scenario s4`, `benchmark-all` | **FAIL** (final split, seeds 207-261) | `artifacts/rel_s4/relation_check.json` | complete | Renderer, visibility-correct ground truth and reappearance scorer are all in place; the capability fails. Final split: 1 visibility gap, **0 recovered by the same track**, 1 by a different track. Capability verdict NO-GO (`docs/VERDICTS.md`). The pre-repair row said "pass" and cited "138 tracks survive from the first third to the last"; that number came from the old check, which a background track satisfied, so it never tested identity |
| 14.1 | S5 deformation | `render_s5` | `benchmark-all` | pass | `benchmark.json` | complete | — |
| 14.1 | S6 common cause and nuisance | `render_s6`, `check_s6` | `benchmark-all` | **FAIL** | `benchmark.json` | complete | check fails: no pair keeps a common factor in play, because a shared additive factor is observationally a constant offset in 2D |
| 14.2 | Stress tests | partial coverage in `tests/*` | — | — | — | partial | low texture, blur and degenerate homography covered; shadows, reflections and observationally-equivalent scenes not systematically |
| 14.3 | Baselines and ablations | `evaluation::grouping::baselines`, `src/factors/baselines.rs` | `grouping::tests`, `factor-bench` | pass | `benchmark.json`, `artifacts/factors/` | partial | three grouping baselines scored through the method's own path; four factor baselines over 90 synthetic cases (`docs/FACTOR_SOLVER_DECISION.md` §5); the ablations in `docs/TEST_AND_BENCHMARK_REPORT.md`. Still missing: a no-hierarchy ablation, an ambiguity-disabled ablation, and any ablation of the tracker's gates beyond the appearance-gate attempts |
| 14.4 | D_dev / D_val / D_final separation | `configs/split_dev.toml`, `split_val.toml`, `split_final.toml` | `docs/ACCEPTANCE_THRESHOLDS.md` registration | pass | - | complete | Three disjoint seed sets (7-61, 107-161, 207-261), identical in every other parameter; thresholds registered before the final run. The dev set carried every hyperparameter choice, including the boundary scale `k` |
| 15.1 | Unit/partition discovery metrics | `evaluation::grouping` | `grouping::tests` | pass | `benchmark.json` | partial | pairwise P/R/F1, false merge and false split, **track ARI and VI** (added during the repair, `GroupingScore::ari` / `vi_bits`). Still missing: a relation-family confusion matrix. ARI here is over region tracks, not pixels |
| 15.2 | Identity tracking metrics | `evaluation::identity` | `identity::tests`, `benchmark-all` | pass | `benchmark.json` | complete | tracks per object, identity switches, tracks with gaps, re-association count and coverage by the largest track; no ID F1 against a matched assignment |
| 15.3 | Dynamics and intervention metrics | — | — | — | — | not implemented | no intervention channel exists |
| 15.4 | Robustness and generalization split | — | — | — | — | not implemented | — |
| 15.5 | Resources | `Timings`, `peak_rss_kb`, p50/p95 in `benchmark-all` | `benchmark-all` | pass | `benchmark.json` | partial | total and per-stage wall time, p50/p95 window time and peak RSS; no CPU utilisation, no allocation volume |
| 18 | CLI and reproducibility manifest | `src/main.rs`, `logging::artifacts` | `benchmark-all` | pass | `benchmark.json` | partial | `render-s1`, `validate-input`, `run`, `scenario-check`, `relation-check`, `benchmark-all`, `factor-run`, `factor-bench`, `benchmark`; manifest carries config and input hashes; no JSONL example and no per-run git commit in the benchmark manifest |
| 19.1 | This table | `docs/REQUIREMENTS_TRACEABILITY.md` | — | — | — | complete | — |
| 20 | Failure-mode tests | scenario checks | `scenario-check`, `relation-check` | S1/S2/S3/S5 pass, S6 fails | `benchmark.json` | partial | the modes covered are merged-into-one-unit, fragmented-articulated, welded-contact and synchronised-change; the other listed modes are untested |

## Measured benchmark (frozen config, one run per scenario)

**Run: pre-repair, commit `3e95c73`. Split: dev, one seed per scenario (S1 7, S2 21, S3 31,
S4 41, S5 51, S6 61). Condition: shared unless the cell names differential.** This table is kept
as the pre-repair baseline it is; it is not the final-split evidence, which is in
`docs/TEST_AND_BENCHMARK_REPORT.md`.

| Scenario | Check | Relation pairs | Hierarchy L | Merges | Grouping F1 | merge-everything F1 | Total ms | Peak RSS |
|---|---|---|---|---|---|---|---|---|
| S1 | unresolved (correct) | 6 | 11.16 | 3 | 0.471 | 0.680 | 1646 | 22.6 MB |
| S2 | pass | 6 | 13.66 | 3 | 0.364 shared / 0.349 differential (region merge 0.000) | 0.626 | 1046 | 22.6 MB |
| S3 | pass | 6 | 13.71 | 3 | 0.371 shared / 0.432 differential (region merge 0.030) | 0.661 | 1040 | 22.6 MB |
| S4 | pass | — | — | — | — | — | — | — |
| S5 | pass | 6 | 10.83 | 3 | 0.356 shared / 0.376 differential | 1.000 | 978 | 22.6 MB |
| S6 | **fail** | 6 | 14.95 | 3 | 0.266 shared / 0.409 differential | 0.474 | 1076 | 22.6 MB |

Identity, same run: 165 tracks for 2-3 objects in every scenario, tracks per object
9.7-17, coverage of an object's visible pixels by its single largest track 0.10-0.34,
identity switches 0-6, no track with a visibility gap. That is the fragmentation the
grouping F1 was already showing, measured from the identity side.

Window time p50/p95: S1 44.4/45.8 ms, S2 41.0/45.1 ms, S3 42.4/44.4 ms, S5
39.6/41.4 ms, S6 43.6/44.8 ms, all at 160x120.

S4: identity continuity holds, but the occlusion stage never fires, so its check
fails. Region merging measured separately on S2: 349 adjacency pairs compared, all
349 have a coupling as best family, 4 merges taken (the configured `max_merges`),
leaving 136 units; grouping F1 0.000 with false-split 1.000, i.e. worse than the
region-level grouping.
