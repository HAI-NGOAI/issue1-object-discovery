# Known limitations

Each item is a measured limitation, not a suspicion.

## Discovery and grouping

* **No stage assembles the fragments of one object.** The pipeline produces on the order of 150
  tracks for scenes holding two bodies. Adjusted Rand index for the implemented grouping on the
  final split is 0.452 (S4 shared), 0.757 (S4 differential), 0.162/0.249 (S2) and at or below
  chance elsewhere. Every discovery hypothesis is worse than that except the boundary graph
  merge on S4 differential (0.256).
* **Boundary evidence is coverage-limited.** Boundaries are measured only where the residual
  field sampled points. Aggregating over windows (median, with a per-edge window count) reduces
  but does not remove missing edges; a pair with no sampled boundary in any window can never
  merge.
* **The boundary statistic is a usable boundary strength, not a sufficient one.** After
  aggregation, group counts reach the right order but ARI never exceeds 0.345, and the scale
  `k` trades scenes against each other.
* **The selected partition is not the best partition.** The selection objective ranks
  hypotheses by evidence agreement, which does not align with object identity on these scenes.

## Identity

* **Occlusion identity is not preserved.** On S4 the object returns on a different track. The
  track carrying the object adopts background regions while the object is hidden, so it never
  goes dormant and re-association is never reached. Motion+size gating was necessary but not
  sufficient; appearance gates were measured and reverted.
* **The drift ambiguity set is not implemented.** The intended fix - keeping the drift patch and
  the returning object as competing continuations instead of committing to one - remains open.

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

* **Pair F1 flatters merge-everything.** It is dominated by background pairs; the single-group
  baseline scores ARI 0 everywhere while scoring pair F1 0.45-1.00. ARI and VI are reported
  alongside it for that reason.
* **S5 is uninformative.** One object in the scene, so merge-everything scores 1.000 by
  construction and no method can be distinguished.
* **Hierarchical organisation has no per-capability metric.** Records reach the snapshot and the
  S6 collapse check consumes them, but parent/child correctness is not measured.
* **S3's regression is not recovered in the tracker.** It is recovered only by discovery's
  partitions, which do not beat the baseline overall.

## Scope

* No pretrained models, no semantic labels, no object-name databases, no scenario-specific
  rules, no ground-truth leakage in inference. Ground truth is read only by `src/evaluation/`.
* Gate 2 and Issue 2 were not attempted.
