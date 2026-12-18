# Acceptance thresholds, registered before the final run

**Registered at: 2026-12-18 09:27 EET, before any run on the final split.**
Everything below was fixed before the final seeds were executed, and the final numbers are
reported against these thresholds whatever they turn out to be. Changing a threshold after
seeing a final number would invalidate the exercise, so none has been changed.

## Splits

| Split | Seeds (S1..S6) | Purpose |
|---|---|---|
| dev | 7, 21, 31, 41, 51, 61 | Development and hyperparameter choice (this is the seed set used all day). |
| val | 107, 121, 131, 141, 151, 161 | Hyperparameter confirmation; never used to design a mechanism. |
| final | 207, 221, 231, 241, 251, 261 | Executed once, after this file was written. |

Each split runs every scenario in both conditions (shared and differential motion).
The only hyperparameter the split is allowed to choose is the boundary-graph scale `k`
(`DiscoveryConfig::boundary_scale`), selected on dev from {2.0, 8.0} and confirmed on val.

## Thresholds

A capability is GO only if it meets its threshold on the **final** split. A single
threshold per capability, with the metric named, so the verdict cannot be renegotiated
afterwards:

| Capability | Metric | GO threshold |
|---|---|---|
| Temporal tracking | mean trajectory span / run length, plus pair F1 of the implemented grouping | span >= 0.8 of the run in >= 4 of 6 scenarios, and pair F1 above merge-everything in >= 2 of 6 |
| Occlusion identity recovery | same-track recovery rate on the S4 visibility gap | >= 0.5 of gaps recovered by the same track |
| Physical-unit discovery | adjusted Rand index of the best discovery hypothesis | ARI >= 0.5 in >= 2 of 6 scenarios, in both conditions |
| Hierarchical organisation | parent/child correctness of the hierarchy record | >= 0.5 precision and recall of parent links where a parent exists |
| Shared-factor recovery | absolute-model verdict on S6 | Supported on S6 differential and not Supported on the two platform-carriage controls |
| Overall Issue 1 | all of the above that are in scope for Gate 1 | every capability above that is claimed must be GO; unclaimed capabilities are reported as unmeasured, not as passes |

Metrics that are reported but not gated: pair precision/recall, false merge and false split
rates, VI, per-stage timings, identity switch counts.

*Annotation added during Stage 1 documentation repair, no threshold changed:* the final split is
seeds 207-261 (S1 207, S2 221, S3 231, S4 241, S5 251, S6 261) per the Splits table above, and the
"Measured on final split" column of `docs/VERDICTS.md` is that split in both conditions.

## How a NO-GO is reported

A capability that misses its threshold is reported as NO-GO with the measured number, the
threshold, and the specific mechanism that failed. No capability is reported as GO on the
strength of a dev or val number.
