# Stage 1 reconciliation: measurement and documentation integrity

**Scope:** Issue 1 master closure, Stage 1 (§1.1 to §1.7): A-1, D-4, E-3, E-4, E-6, E-7, E-8,
E-13, E-14, F-1 to F-7, and the stale rows in the B register.
**Date:** 2026-12-18.
**What this stage changed:** documents, plus one source comment. No inference code, no
threshold, no benchmark scene, no verdict.
**What this stage did not do:** it did not re-run any benchmark. Every number below is quoted
from an existing record; where no record exists, the cell says so instead of being filled.

---

## 1. What counts as evidence here, and what is missing

The master file asks that every corrected number be traceable to an artifact in the
repository. This tree does not contain the artifacts. Four evidence tiers are therefore used,
and every correction below names the tier it rests on:

| Tier | Meaning | Example |
|---|---|---|
| **T1** | The artifact itself, present in the tree | `configs/split_final.toml` (seeds 207–261) |
| **T2** | A document that reports an artifact, with the artifact path named | `docs/TEST_AND_BENCHMARK_REPORT.md` final-split table |
| **T3** | The chronological measurement record, `HISTORY.txt` | the dev-split ARI tables |
| **T4** | The source code as it stands at this commit | `src/evaluation/grouping.rs` |

**The `artifacts/` directory is not in this tree.** There is no `artifacts/final/`,
`artifacts/benchmark_all/`, `artifacts/factors/` or any other artifact directory, and there is
no `.git` in the archive. This has three consequences that the reader must carry:

1. Final-split numbers are **T2**: they exist only as the tables in
   `docs/TEST_AND_BENCHMARK_REPORT.md`, `docs/VERDICTS.md` and `docs/KNOWN_LIMITATIONS.md`.
   They cannot be re-derived here. Where those documents agree, the number is treated as
   settled; where they disagree, the disagreement is recorded as unresolved rather than
   resolved by preference.
2. Dev-split numbers are **T3** where `HISTORY.txt` records them, and T2 otherwise.
3. Two path conventions are in use for the same artifact and neither exists in the tree: the
   master file and `docs/TEST_AND_BENCHMARK_REPORT.md` imply `artifacts/final/benchmark.json`,
   while `docs/REQUIREMENTS_TRACEABILITY.md` defines `artifacts/benchmark_all/benchmark.json`.
   See N-3.

---

## 2. Master reconciliation table

Each row is one contradiction from the master file. "Resolved" means the conflict is settled
by evidence; "unresolved" means the artifacts cannot settle it and the documents now say so.

### 2.1 A-1 / E-13: the tracking count

| Field | Content |
|---|---|
| **Documents in conflict** | `docs/VERDICTS.md` (temporal tracking row): "pair F1 is below merge-everything in **0 of 6** scenes". Its own measured basis, the final-split table in `docs/TEST_AND_BENCHMARK_REPORT.md`. |
| **What the evidence says (T2)** | Final split, implemented grouping vs merge-everything pair F1: S1 0.459/0.381 vs 0.632/0.667; S2 0.544/0.628 vs 0.819/0.871; S3 0.297/0.340 vs 0.647/0.654; **S4 0.798/0.901 vs 0.808/0.758**; S5 0.453/0.401 vs 1.000/1.000; S6 0.263/0.373 vs 0.472/0.538. The implemented grouping is below merge-everything in 11 of 12 scene-condition cells; the exception is S4 differential, 0.901 against 0.758. |
| **Resolution** | The count is **1 of 6 scenes** (1 of 12 scene-condition pairs), not 0 of 6. `docs/VERDICTS.md` was the wrong document: it transcribed a count instead of computing one from its own table. Corrected in `docs/VERDICTS.md`; the table it rests on is unchanged. |
| **Verdict effect** | None. The registered threshold is "pair F1 above merge-everything in >= 2 of 6". Measured 1. Tracking stays NO-GO. |
| **Status** | Resolved. |

### 2.2 D-4: span table for all six scenes

| Field | Content |
|---|---|
| **Requirement** | A span table covering six scenes in both conditions, because the tracking threshold's first conjunct is a span condition and it is currently asserted for S1 only. |
| **What the evidence says** | The only span record in the tree is S1, on the **default** config (`configs/default.toml`, 24 frames, seed 7): "140 trajectories, mean span 24 of 24 windows, 0 gaps" (`docs/REPAIR_STATUS.md`, T2). `HISTORY.txt` contains no span measurement for any scene (T3: the word does not occur in it). No artifact carries per-scene spans. |
| **Resolution** | The table is published in `docs/TEST_AND_BENCHMARK_REPORT.md` with S1 filled and the other eleven cells marked **not measured**, together with the command that produces them and the fields each row must carry. Inventing the missing eleven cells would be the defect this stage exists to remove, so they are left empty and named. |
| **Verdict effect** | None, but it changes the *stated basis* of the tracking verdict, see `docs/VERDICT_IMPACT.md`. |
| **Status** | Partially resolved: table structure and one row resolved, eleven cells unresolved (no artifact, no toolchain in this environment to produce one). |

### 2.3 E-3: the pair-F1 explanation

| Field | Content |
|---|---|
| **Documents in conflict** | `docs/KNOWN_LIMITATIONS.md` ("It is dominated by background pairs"), the header comment of `src/evaluation/grouping.rs` ("most pairs are background pairs"), and `docs/REPAIR_REPORT.md` ("because pair F1 is dominated by the background majority class"), against the code. |
| **What the evidence says (T4)** | `score_partition` in `src/evaluation/grouping.rs` skips every pair whose ground-truth label is zero (the `li == 0` and `lj == 0` guard at the top of the pair loop). Background pairs are not counted in precision, recall or F1 at all. The ARI/VI pass applies the same exclusion. |
| **Resolution** | The stated explanation is false and was corrected in all three places. The real cause is **label imbalance between objects**: with two objects of sizes s1 and s2, same-object pairs are `s1(s1-1)/2 + s2(s2-1)/2` and cross-object pairs are `s1*s2`; merge-everything scores `2*same / (2*same + cross)`, which depends only on the size ratio. With one object (S5) there are no cross pairs and the score is 1.000 by construction, which is why S5 is uninformative rather than favourable. |
| **Verdict effect** | None. The explanation of a metric's behaviour is not a threshold. |
| **Status** | Resolved. |

### 2.4 E-14 / F-4: every table labelled with split and seeds

| Field | Content |
|---|---|
| **Documents in conflict** | `docs/REPAIR_STATUS.md` presents a 12-row grouping table with no split and no seeds. `docs/VERDICTS.md` quotes "S4 differential 0.757" (final split) while `docs/REPAIR_STATUS.md` quotes "S4 differential 0.447" (a different run). `docs/KNOWN_LIMITATIONS.md` names the final split but not the seeds. |
| **What the evidence says** | The `REPAIR_STATUS.md` table is the **dev** split: its S4 shared pair F1 is 0.881, which is the dev-split "after" value in `docs/REPAIR_REPORT.md` and `docs/TEST_AND_BENCHMARK_REPORT.md`; its S1 0.680, S3 0.311, S5 0.516 and S6 0.317 match the dev row set exactly. The 0.757 in `docs/VERDICTS.md` is the final-split S4 differential track ARI, and it is corroborated by `docs/TEST_AND_BENCHMARK_REPORT.md` (0.452 / 0.757) and `docs/KNOWN_LIMITATIONS.md` (0.452 / 0.757). |
| **Resolution** | The two numbers are not in conflict: they are different splits. 0.447 is a **dev-split** value in a table that never said so; 0.757 is the **final-split** value. Both documents now carry split and seeds on every table. |
| **Status** | Resolved for 0.757. The value **0.447 itself is unresolved**: it has no artifact in this tree and no entry in `HISTORY.txt` (which records 0.684 for S4 differential both before and after the condition was made real, and then records that all earlier S4 differential numbers were reruns of the shared condition). `docs/REPAIR_STATUS.md` now marks that cell as unreproducible rather than presenting it as measured. |

### 2.5 F-1 to F-7: the documentation contradictions

| ID | Documents in conflict | What the evidence says | Resolution | Status |
|---|---|---|---|---|
| **F-1** | `docs/DATA_PROTOCOL.md`: "Only S1 is rendered. S2 … S6 are not implemented"; "Development/validation/final seeds are not separated" | T1: `src/evaluation/scenarios.rs` renders all six (`render_s1` 345, `render_s2` 1012, `render_s3` 1016, `render_s4` 1000, `render_s5` 1004, `render_s6` 1008); `configs/split_dev.toml`, `split_val.toml`, `split_final.toml` exist with disjoint seeds 7–61 / 107–161 / 207–261; `docs/ACCEPTANCE_THRESHOLDS.md` registers the three splits | Rewritten against the post-repair tree; the earlier text is preserved as a dated superseded block at the end of the document | Resolved |
| **F-2** | `docs/PARAMETER_CALIBRATION.md`: "None of steps 1-6 has been done"; "there is no validation or final split yet" | T1/T2: step 5 is done, `docs/ACCEPTANCE_THRESHOLDS.md` was registered at 2026-12-18 09:27 EET before the final run, and `docs/VERDICTS.md` reports the final numbers against those thresholds. Steps 1–4 are genuinely not done (no pilot set spanning difficulty, no development-only ranges, no sensitivity analysis, no frozen validation configuration). Step 6 is not reached as far as the record shows: nothing records a parameter change after the final run | Rewritten to state step by step which are done and which are not | Resolved |
| **F-3** | `docs/REQUIREMENTS_TRACEABILITY.md` row 14.1 (S4): result "pass", limitation "identity is preserved across the occlusion (138 tracks survive…)" | T2: the final split has 1 visibility gap, 0 recovered by the same track, 1 by a different track (`docs/TEST_AND_BENCHMARK_REPORT.md`, `docs/VERDICTS.md`). The "138 tracks survive" number is a pre-repair observation of the *old* S4 check, which a background track satisfied | Rewritten to FAIL / NO-GO against the reappearance scorer, with the pre-repair sentence kept and labelled | Resolved |
| **F-4** | `docs/REPAIR_STATUS.md` ARI numbers | See §2.4 | Labelled with split and seeds; the one unreproducible cell marked | Resolved / one cell unresolved |
| **F-5** | `docs/REQUIREMENTS_TRACEABILITY.md` row 4: "no `relations` or `hierarchy_alternatives` array inside the snapshot itself" | T4: `src/pipeline/snapshot.rs` carries `units` (209), `trajectories` (214), `relations` (219), `hierarchy` (222) and `factor` (228); `src/pipeline/runner.rs` populates them at 827–843 and rewrites the final window | Rewritten against the current struct, with the line references | Resolved |
| **F-6** | The claim that discovery does not beat the baseline on S3 | T2: final-split track ARI, implemented grouping vs best discovery hypothesis: S3 shared −0.052 vs 0.003, S3 differential 0.024 vs 0.047. Discovery is above merge-everything (0.000 by construction) on S3 in both conditions and above the implemented grouping there. It is *not* above the implemented grouping on S2 (0.162/0.249 vs 0.012/0.010), S4 (0.452/0.757 vs 0.034/0.256) or S6 differential (0.045 vs −0.036), and it is below chance on S1 in both conditions (−0.068/−0.067) | Corrected to the numbers above. **The master file's proposed wording, "beats on S3 and S4 differential, not other four", was not used because the artifacts do not support it**: on S4 differential discovery is 0.256 against the implemented 0.757, i.e. it loses. Recorded as N-1 in §3 | Resolved, with the master's wording rejected on evidence |
| **F-7** | (a) Hierarchy has three statuses: `docs/VERDICTS.md` "NO-GO (unmeasured)", `docs/REPAIR_STATUS.md` "UNMEASURED as a capability", `docs/REQUIREMENTS_TRACEABILITY.md` rows 10.1–10.3 "partial"/"complete". (b) Test counts: `docs/AUDIT_REPORT.md` 212 (190 lib + 22 integration) vs `README.md` and `docs/TEST_AND_BENCHMARK_REPORT.md` 217 lib + 22 integration. (c) Formatting: audit says `cargo fmt --check` fails, README says "cargo fmt clean". (d) Baselines: traceability row 14.3 says "no factor-solver baselines in the pipeline", while `src/factors/baselines.rs` and the 90-case suite exist | (a) T2/T4: no parent/child metric is computed anywhere, so the capability status is unmeasured. (b) T3: the audit is of commit `3e95c73`, before the repair; the repair added tests. (c) Same: the audit's formatting result is that commit's. (d) T4: `src/factors/baselines.rs` implements four baseline families, and `docs/FACTOR_SOLVER_DECISION.md` §5 reports them over 90 cases | (a) One canonical status: **NO-GO (unmeasured)**, used in both documents; the traceability rows stay requirement-level and now say so explicitly. (b) Both counts kept, each labelled with the commit it belongs to. (c) The audit is banner-marked as a pre-repair audit. (d) Row 14.3 corrected | Resolved |

### 2.6 Stale rows in the B register

The B rows are the failure-mode table in `docs/FAILURE_MODES.md`, in order. Each was checked
against the tree at this commit (T4) and, where it quotes a number, against the document that
owns the number (T2/T3).

| Row | The row said | What the tree says | Action |
|---|---|---|---|
| **B-1** | "Regions are never merged by motion similarity… The unit-level decision is out of scope (Gate 4)" | `src/discovery/mod.rs` builds pairwise evidence whose objective term is `exp(-motion_distance_px / motion_tolerance_px)` (line 342) and `boundary_graph_merge` merges region tracks outright; `src/units/` decides unit hypotheses; `src/factors/absolute.rs` has a `CommonMode` verdict (61, 368) that names exactly the platform-carriage case | Rewritten: motion-similarity grouping now exists, and the platform case has a named verdict, but the unit-level decision still abstains |
| **B-2** | "Not applicable yet. No S2 scenario exists" | `configs/default.toml` `[scenario_s2]`; `render_s2` at `scenarios.rs:1012`; S2 runs in both conditions in the benchmark | Rewritten |
| **B-3** | "Not applicable yet. No S3 scenario; no rigid-union relation exists to be wrong about" | `[scenario_s3]`; `render_s3` at 1016; contact is scored | Rewritten |
| **B-4** | "No illumination scenario exists to test it" | **Still true.** No renderer produces an illumination or shadow variation: all six multi-body scenarios go through `render_multi_bodies` (738), which varies background gradient, blobs, body colour, body texture and noise, and never brightness. S6 is three disjoint units sharing one external displacement (`s6_bodies`, 924), not an illumination variant | **Left unchanged.** The master file asks for B-4 to be corrected, but correcting it would assert a scene that does not exist. Recorded as N-6 |
| **B-8** | "Structural. Nothing downstream treats a region as an object; tracking splits and merges across boundaries" | `boundary_graph_merge` merges region tracks using shared-boundary residual discontinuity, and unit discovery groups regions into units. Boundaries are now the merge criterion, not just a segmentation artifact | Rewritten |
| **B-9** | "Not applicable yet. No factor solver exists" | `src/factors/` (PDHG solver, absolute model, baselines, complexity), wired into the normal run at `runner.rs:827` via `build_factor_record` (1050) | Rewritten |
| **B-12** | "Tested. Ambiguity within `tracking.ambiguity_margin` produces unresolved tracks with both hypotheses; a region explained by two occluded tracks gets two parents" | The mechanism exists and is unit-tested, but on the benchmark it never fires: on S4 the track adopts background regions during the gap and never goes dormant, so re-association is never reached (`docs/REPAIR_STATUS.md`, `docs/VERDICTS.md`). Ambiguity is now also represented downstream (`selected: None` in discovery at `discovery/mod.rs:625`; ambiguity sets in `hierarchy::build_ambiguity_sets`) | Rewritten: mechanism tested, never exercised on a benchmark scene, and now present at three levels |
| **B-13** | "Tested. Dropped-by-cap counts, probe coverage and a recall note are in every snapshot. Recall against ground truth is not measured, and the note says so" | The note is real and still says exactly that (`src/graph/mod.rs:382-387`). What is stale is the word "Tested": the caps are *reported*, not tested, no recall loss is measured | Rewritten: reported, not tested |
| **B-14** | "Not applicable yet. No beam search exists" | `hierarchy::beam_greedy_search` at `src/hierarchy/mod.rs:334`, with a test that the result is reported as approximate | Rewritten |
| **B-15** | "Not applicable yet. No SVD in the pipeline" | The PDHG primal step runs a full SVD per step, measured at 9.8 µs (8×12) to 533.1 µs (48×64) (`docs/FACTOR_SOLVER_DECISION.md` §6, `src/factors/complexity.rs`). The *normal run's* factor record is produced by the absolute model, which fits gains in closed form and calls no SVD | Rewritten precisely: SVD exists, is measured, and is on the `factor-run`/`factor-bench` path, not the `run` path |
| **B-16** | "Not done, and stated. No final test set exists; parameters are development guesses" | The final split exists (seeds 207–261) and was executed once, after thresholds were registered. Parameters are still uncalibrated | Rewritten; the second half kept |

---

## 3. Contradictions found during this stage that the master file does not list

| ID | What conflicts | Evidence | Resolution |
|---|---|---|---|
| **N-1** | The master file's proposed correction to F-6 ("beats on S3 and S4 differential") does not match the final-split numbers | T2: S4 differential track ARI is 0.256 for the best discovery hypothesis against 0.757 for the implemented grouping | The correction was written to the numbers instead. Logged here because the instruction and the evidence disagree |
| **N-2** | `docs/REPAIR_STATUS.md`'s "best discovery hypothesis" column is an envelope over three different runs, not one method | T3, `HISTORY.txt`: S1 shared 0.086 is the last-window graph merge at k=2; S2 shared 0.001 is last-window k=2; S3 differential 0.088 is aggregated k=8; S6 shared 0.124 is last-window k=2. Each cell is the best of {last-window k=2, aggregated k=2, aggregated k=8}. One cell traces to no run at all: S1 differential 0.165, see N-9 | Column relabelled for what it is. It favours discovery (it is a per-cell maximum that includes a superseded boundary estimator), so the discovery NO-GO rests on the most generous reading and is unaffected |
| **N-3** | Two artifact path conventions, neither present in the tree | T1/T2: master and `TEST_AND_BENCHMARK_REPORT.md` imply `artifacts/final/benchmark.json`; `REQUIREMENTS_TRACEABILITY.md` defines `artifacts/benchmark_all/benchmark.json` | Recorded; the Stage 1 span table names the path it expects and flags the ambiguity rather than picking one |
| **N-4** | `docs/VERDICTS.md`: "moved four scenarios' pair F1 up by 0.08 to 0.26" | T2/T3: dev before→after is S1 +0.209, S2 +0.256, S4 +0.103, S5 +0.152, S6 +0.073, S3 −0.060. Four scenarios moved up by 0.10 to 0.26; 0.08 is below the smallest of the four and is only reached if S6 (five scenarios) is counted | Corrected to "four scenarios by 0.10 to 0.26, with S6 up 0.07 and S3 down 0.06" |
| **N-5** | `docs/VERDICTS.md` states the span conjunct as satisfied ("spans hold") on the strength of S1 alone | T2: the only span measurement in the tree is S1 on the 24-frame default config, 24 of 24 windows. There is no span record for S2–S6 | Corrected: the span conjunct is established on S1 and unmeasured on the other five scenes; the verdict rests on the pair-F1 conjunct, which fails independently. Verdict unchanged, basis corrected, see `docs/VERDICT_IMPACT.md` |
| **N-6** | The master file's issue register describes S6 as "common cause with illumination and shadow variants" and asks for B-4 to be corrected; the renderer has no illumination or shadow variant | T4: `s6_bodies` (924) is three disjoint units sharing one displacement; `render_multi_bodies` (738) never varies brightness | B-4 left unchanged and the register's S6 description recorded as unsupported by the code. This is a benchmark-scope question, not a documentation one, and the scenes are owned by another agent |
| **N-7** | `docs/VERDICTS.md` says "S6 differential is Rejected by the held-out model" while `docs/REPAIR_STATUS.md` and `docs/KNOWN_LIMITATIONS.md` say the S6 verdict is withheld | T2: both are true at different levels, the model returns Rejected, and the reported verdict is withheld behind `ABSOLUTE_MODEL_VALIDATED = false` | Wording made explicit in `docs/VERDICTS.md`: model verdict Rejected, reported verdict withheld, threshold therefore not met |
| **N-8** | `docs/REPAIR_REPORT.md` says ARI "reaches 0.5 in one of twelve scenario-condition pairs" and `docs/VERDICTS.md` says the same; `docs/TEST_AND_BENCHMARK_REPORT.md` shows S4 shared at 0.452 | T2: 0.452 < 0.5, so exactly one cell (S4 differential 0.757) clears the bar | No contradiction: 0.452 is below the bar and is not counted. Verified and left alone |
| **N-9** | `docs/REPAIR_STATUS.md` best-discovery column: one cell traces to no run | T3: S1 differential 0.165 does not match any differential boundary-graph ablation in `HISTORY.txt`; the only 0.165 in the record is S1 **shared** at k=8 with aggregated boundaries | Cell annotated in `docs/REPAIR_STATUS.md` as a probable transcription of the shared condition, not evidence about S1 differential |
| **N-10** | The registered protocol says the boundary scale `k` is confirmed on the val split; no val run is recorded | T1/T3: `docs/ACCEPTANCE_THRESHOLDS.md` states "selected on dev from {2.0, 8.0} and confirmed on val"; `HISTORY.txt` contains no val-split run, and `docs/TEST_AND_BENCHMARK_REPORT.md` reports `k=2` (the config default) for the final split | Recorded in `docs/PARAMETER_CALIBRATION.md` step 4 as an unrecorded confirmation. The final run's `k` is stated, so the numbers are reproducible; what is missing is evidence the val step happened |

---

## 4. What was changed, file by file

| File | Change |
|---|---|
| `docs/VERDICTS.md` | A-1 count 0→1 of 6 with the exception named; span conjunct restated as S1-only; N-4 arithmetic; N-7 wording; every table labelled with split and seeds |
| `docs/REPAIR_STATUS.md` | Every table labelled with split (dev, seeds 7–61) and the ARI columns named as track ARI; the 0.447 cell marked unreproducible; best-discovery column relabelled (N-2); hierarchy status made canonical; the S3 sentence corrected (F-6) |
| `docs/KNOWN_LIMITATIONS.md` | E-3 explanation replaced with label imbalance; ARIs named as track ARI (E-4); the S3 sentence corrected (F-6) |
| `docs/TEST_AND_BENCHMARK_REPORT.md` | Seeds added to both benchmark tables; ARI named as track ARI; the D-4 span table added with its unmeasured cells named; DAVIS pointer carries the precision caveat (E-8) |
| `docs/DATA_PROTOCOL.md` | Rewritten for the post-repair tree (F-1), earlier text preserved as a superseded block |
| `docs/PARAMETER_CALIBRATION.md` | Step-by-step status (F-2), earlier text preserved as a superseded block |
| `docs/REQUIREMENTS_TRACEABILITY.md` | Rows 4 (F-5), 14.1 S4 (F-3), 14.3 (F-7d), 15.1, 14.4 and the recommendation section corrected; every table labelled |
| `docs/FAILURE_MODES.md` | B-1, B-2, B-3, B-8, B-9, B-12, B-13, B-14, B-15, B-16 rewritten; B-4 left as it stands with the reason recorded (N-6) |
| `docs/AUDIT_REPORT.md` | Banner-marked as a pre-repair audit of `3e95c73`, so its test count and formatting result are read as that commit's (F-7b, F-7c); tables labelled |
| `docs/DAVIS_DIAGNOSTIC.md` | ARI named as pixel ARI (E-4); the precision caveat moved into the table caption (E-8) |
| `docs/ACCEPTANCE_THRESHOLDS.md` | Annotation only: the seed set named under the thresholds table. No threshold text changed |
| `docs/FACTOR_SOLVER_DECISION.md` | Tables labelled with their split/seeds (these are synthetic families, not a split, stated) |
| `docs/REPAIR_REPORT.md` | Dev table labelled; the pair-F1 sentence corrected (E-3) |
| `README.md` | Test counts labelled with the commit they belong to; status paragraph points at the reconciliation |
| `src/evaluation/grouping.rs` | Header comment corrected (E-3). Comment only; no code changed |
| `docs/RECONCILIATION.md` | This document |
| `docs/VERDICT_IMPACT.md` | The owner-decision list |

---

## 5. Corrections not applied, and why

| Item | Why not |
|---|---|
| **E-6** `object_modes` per object, not first only | The defect is real and is in `src/experiments/h1/metrics.rs:337-356`, which computes `object_modes` over `gt_objects.first()` only. That directory is owned by another agent this stage must not touch. The fix is one loop: iterate every ground-truth object and report a per-object mode count (or the count for the object with the largest visible area) instead of the first. Reported for the owner, not applied |
| **E-7** `pixel_purity` against foreground labels only | Same file, same reason: `metrics.rs:202-232` accumulates purity over `truth.object_id[i]` including 0, so a component covering background is scored pure. Fix: restrict the counts to foreground labels, or report both foreground-only and all-label purity |
| **D-4** span cells for S2–S6 | No artifact carries them and this environment has no Rust toolchain, so they cannot be measured here. The table and its producer command are published; the cells say not measured |
| **A-1** test that derives the count from the artifact | The master file's sketch loads `artifacts/final/benchmark.json`, which does not exist at either of the two path conventions in use (N-3). Adding an untested test that cannot compile against the current tree would break the build for the two agents working in `src/`. The contract is specified in §6 instead |
| **B-4** illumination row | Correcting it would assert a scenario the renderer does not produce (N-6) |

## 6. Test contracts specified but not written

Two tests are specified rather than added, because both depend on artifacts that are not in the
tree and neither can be compiled or run in this environment. Writing an unverified test into a
tree that two other agents are building would be worse than specifying it.

**Tracking count from the artifact.** Load the final-split benchmark artifact; for each of the
six scenes and both conditions compare the implemented grouping's pair F1 against
merge-everything; count a scene as "above" when at least one of its two conditions is above;
assert the count equals 1; derive the verdict string from the count, never from typed prose.
Precondition: the artifact path must be settled first (N-3).

**Span table.** For each scene and condition, report trajectory count, mean span, mean span as
a fraction of the run length, and gap count, from the per-run trajectory summary the final
snapshot already carries (`WindowSnapshot::trajectories`). The assertion is on the ratio, not on
the absolute span, so scenes with different frame counts are comparable.

## 7. One thing a reader should not infer from this document

Nothing here re-measures the system. The final-split numbers are the ones already published,
now labelled and cross-checked against each other. A number that only one document reports and
that no artifact in the tree carries is marked unreproducible, not promoted to fact.
