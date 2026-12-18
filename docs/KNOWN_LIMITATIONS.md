# Known limitations

Each item is a measured limitation, not a suspicion.

Splits: discovery and grouping numbers are the **final** split, **seeds 207-261** (S1 207, S2
221, S3 231, S4 241, S5 251, S6 261), both conditions. Identity numbers are the same final run.
**ARI in this document is track ARI**, over region tracks, and is never compared with the
pixel-level ARI in `docs/DAVIS_DIAGNOSTIC.md`.

## Discovery and grouping

* **No stage assembles the fragments of one object.** The pipeline produces on the order of 150
  tracks for scenes holding two bodies. Track ARI for the implemented grouping on the final
  split is 0.452 (S4 shared), 0.757 (S4 differential), 0.162/0.249 (S2) and at or below chance
  elsewhere. Every discovery hypothesis is worse than that except the boundary graph merge on S4
  differential (0.256).
* **Boundary evidence is coverage-limited.** Boundaries are measured only where the residual
  field sampled points. Aggregating over windows (median, with a per-edge window count) reduces
  but does not remove missing edges; a pair with no sampled boundary in any window can never
  merge.
* **The boundary statistic is a usable boundary strength, not a sufficient one.** After
  aggregation, group counts reach the right order but track ARI never exceeds 0.345 (dev split,
  seeds 7-61), and the scale `k` trades scenes against each other.
* **The selected partition is not the best partition.** The selection objective ranks
  hypotheses by evidence agreement, which does not align with object identity on these scenes.

## Identity

* **Occlusion identity is not preserved.** On S4 the object returns on a different track. The
  track carrying the object adopts background regions while the object is hidden, so it never
  goes dormant and re-association is never reached. Motion+size gating was necessary but not
  sufficient; appearance gates were measured and reverted.
* **The drift ambiguity set is not implemented.** The intended fix, keeping the drift patch and
  the returning object as competing continuations instead of committing to one, remains open.

## Shared-factor reasoning

* **The absolute model cannot separate a cause from carriage.** On real data the per-entity
  gain spread is 0.55-1.6 and the delay spread 0-6 windows even where the verdict is Rejected,
  which means the free per-entity delays are fitting noise. Held-out scoring made the model
  conservative (it rejects S6 differential, the true positive) without making it discriminative.
* **The entity set is unvalidated.** Entities come from the discovery partition, which is itself
  unvalidated, so a factor fit on wrong entities cannot be identified regardless of the delay
  search.
* **The S6 verdict is withheld** behind `ABSOLUTE_MODEL_VALIDATED = false` rather than passed.

## Measurement

* **Pair F1 is inflated by label imbalance between objects.** Background pairs are excluded in
  `score_partition` (`src/evaluation/grouping.rs`), so they are not in the number. What inflates
  it is the object-size ratio: with two objects of sizes s1 and s2, same-object pairs are
  `s1(s1-1)/2 + s2(s2-1)/2` and cross-object pairs are `s1*s2`, so merge-everything scores
  `2*same / (2*same + cross)`, which depends only on the ratio. With one object there are no
  cross pairs and the score is 1.000 by construction. That is why merge-everything scores pair
  F1 0.472-1.000 on the final split while scoring track ARI 0 everywhere. Track ARI and VI are reported alongside for
  that reason.
* **S5 is uninformative.** One object in the scene, so merge-everything scores 1.000 by
  construction and no method can be distinguished.
* **Hierarchical organisation has no per-capability metric.** Records reach the snapshot and the
  S6 collapse check consumes them, but parent/child correctness is not measured. The capability
  status is NO-GO (unmeasured).
* **S3's tracker regression is not recovered by the tracker.** It is recovered by discovery's
  partitions, which are above merge-everything on S3 in both conditions (track ARI 0.003 shared,
  0.047 differential against 0.000 by construction) and above the implemented grouping there
  (-0.052 and 0.024). Discovery is still below the implemented grouping on S2, S4 and S6
  differential, and below chance on S1 in both conditions, so this does not rescue the
  discovery verdict.

## Scope

* No pretrained models, no semantic labels, no object-name databases, no scenario-specific
  rules, no ground-truth leakage in inference. Ground truth is read only by `src/evaluation/`.
* Gate 2 and Issue 2 were not attempted.

## Revision note

This document previously said pair F1 "is dominated by background pairs". That is false: the
scorer skips every pair with a zero ground-truth label. The explanation above replaces it, and
the same correction was made in `src/evaluation/grouping.rs` and `docs/REPAIR_REPORT.md`. The
S3 sentence previously said discovery's partitions "do not beat the baseline overall"; it now
gives the numbers for where they do and do not. Every number is now labelled with its split, and
ARI is named as track ARI so it is not confused with the pixel-level ARI in
`docs/DAVIS_DIAGNOSTIC.md`. No verdict changed. Details: `docs/RECONCILIATION.md` §2.3, §2.5
(F-6), §2.5 (E-14).
