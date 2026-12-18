# Final verdicts

Thresholds were registered in `docs/ACCEPTANCE_THRESHOLDS.md` at 2026-12-18 09:27 EET, before
the final split was executed. The numbers below are from that single final run.

**Split: final. Seeds: 207–261** (S1 207, S2 221, S3 231, S4 241, S5 251, S6 261), each scene in
both conditions (shared and differential motion). Every number in this document is from that
split unless a row says otherwise. Evidence: the final-split tables in
`docs/TEST_AND_BENCHMARK_REPORT.md`; provenance and open questions in
`docs/RECONCILIATION.md`.

| Capability | Threshold | Measured on final split | Verdict |
|---|---|---|---|
| Temporal tracking | trajectory span >= 0.8 of run in >= 4/6 scenes **and** pair F1 above merge-everything in >= 2/6 | pair F1 is above merge-everything in **1 of 6** scenes (S4 differential: 0.901 against 0.758; below in the other 11 of 12 scene-condition pairs). Span evidence exists for **S1 only** (mean span equals the run length on the 24-frame default config); spans for S2–S6 are unmeasured | **NO-GO** |
| Occlusion identity recovery | >= 0.5 of visibility gaps recovered by the same track | S4: 0 of 1 gap by the same track, 1 by a different track | **NO-GO** |
| Physical-unit discovery | ARI >= 0.5 in >= 2/6 scenes, both conditions | track ARI >= 0.5 in **1 of 12** scene-condition pairs (S4 differential 0.757; S4 shared is 0.452 and does not clear the bar) | **NO-GO** |
| Hierarchical organisation | >= 0.5 precision and recall of parent links | no parent/child metric computed; records reach the snapshot and are consumed by the S6 check | **NO-GO (unmeasured)** |
| Shared-factor recovery | Supported on S6 differential and not Supported on the platform-carriage controls | the held-out model returns Rejected on S6 differential (the true positive), and Supports S3-shared, a carriage case. The reported verdict is withheld behind `ABSOLUTE_MODEL_VALIDATED = false` | **NO-GO** |
| Overall Issue 1 | every claimed capability GO | no capability is GO | **NO-GO** |

Two definitions that travel with the numbers above:

* **pair F1** is computed over region-track pairs only, with every pair involving an unlabelled
  (background) track excluded (`src/evaluation/grouping.rs`, `score_partition`). It is inflated
  by label imbalance between objects, not by background pairs: with two objects of sizes s1 and
  s2, merge-everything scores `2*same / (2*same + cross)` with `same = s1(s1-1)/2 + s2(s2-1)/2`
  and `cross = s1*s2`, which depends only on the size ratio. With one object (S5) there are no
  cross pairs and the score is 1.000 by construction.
* **ARI** in this document is **track ARI**, over the same scored tracks. It is not the
  pixel-level ARI reported in `docs/DAVIS_DIAGNOSTIC.md`, which is computed over pixels. The two
  are different measurements and are never compared.

## What the NO-GOs mean

They are not statements that nothing works. What works and is measured:

* The system runs end to end on raw frames, deterministically, with every threshold in versioned
  config, and every reasoning stage reaches the product snapshot.
* Temporal evidence is represented properly: trajectories with separate channels, dormant-track
  prediction, motion-consistency gating. That work moved four scenarios' pair F1 up by 0.10 to
  0.26 on the dev split (S1 +0.21, S2 +0.26, S4 +0.10, S5 +0.15), with S6 up 0.07 and S3 down
  0.06.
* Two benchmark scenes were broken and are now honest: S4 occludes and fails, and its
  differential condition is no longer a duplicate of its shared condition.

What does not work: fragment assembly into physical units, identity across occlusion, and
separation of a shared cause from shared carriage. Those three are the substance of Issue 1, and
on the evidence measured here they are not demonstrated.

## What would change a verdict

* Occlusion identity: the drift ambiguity set (competing continuations instead of a commit),
  which is designed and not implemented.
* Discovery: an evidence channel that survives the fact that every body in these scenes shares
  one global translation, or a segmentation that does not fragment one body into many regions.
* Shared factor: a validated discrimination between cause and carriage, with a regularised delay
  search and an entity set that is itself validated.

## Revision note

This document previously stated that pair F1 was below merge-everything in "0 of 6" scenes. Its
own measured table shows S4 differential at 0.901 against 0.758, so the count is 1 of 6. The
count was transcribed rather than computed; it is now stated with the exception named. The
verdict is unchanged: 1 does not reach the registered threshold of 2 of 6. The span conjunct is
also restated, because the only span measurement in the tree covers S1. Details:
`docs/RECONCILIATION.md` §2.1, §3 (N-4, N-5, N-7).
