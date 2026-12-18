# Stage 1: corrections that could touch a verdict

**Audience:** the owner. Stage 1 was not allowed to change a verdict, and did not. This page
exists so the owner can see which corrections came near one, and decide the near ones
separately.

**Bottom line: no correction in Stage 1 changes any verdict.** Two change the *stated basis* of
a verdict without changing it, and one sits exactly one measurement away from flipping a
capability. All three are listed below with the arithmetic.

Split for every number on this page: **final, seeds 207–261** (S1 207, S2 221, S3 231, S4 241,
S5 251, S6 261). Evidence tier: T2, the final-split tables in
`docs/TEST_AND_BENCHMARK_REPORT.md`, cross-checked against `docs/VERDICTS.md` and
`docs/KNOWN_LIMITATIONS.md`. See `docs/RECONCILIATION.md` §1.

---

## 1. Corrections that would change a verdict

**None.** Every corrected number leaves its verdict NO-GO. The table shows why for the two
that moved:

| Correction | Old | Corrected | Threshold | Verdict before | Verdict after |
|---|---|---|---|---|---|
| A-1 / E-13 tracking count (pair F1 above merge-everything) | 0 of 6 | **1 of 6** (S4 differential 0.901 vs 0.758) | >= 2 of 6 | NO-GO | NO-GO |
| F-4 S4 differential track ARI, if the dev value were mistaken for the final value | 0.447 read as final | **0.757 is the final value**; 0.447 is a dev-split cell with no artifact | >= 0.5 in >= 2 of 12 cells | NO-GO | NO-GO (0.447 also fails the bar) |

## 2. Corrections that change the stated basis of a verdict (owner should see these)

### 2.1 The tracking verdict now rests on one conjunct, not two

`docs/VERDICTS.md` said "spans hold (mean span equals the run length on S1), but pair F1 is
below merge-everything in 0 of 6". The span threshold is "span >= 0.8 of the run in >= 4 of 6
scenes". **There is span evidence for S1 only**, 140 trajectories, mean span 24 of 24 windows,
0 gaps, on the 24-frame default config (`docs/REPAIR_STATUS.md`). No record in the tree carries
spans for S2–S6, and `HISTORY.txt` does not contain the word.

So the first conjunct is **established on 1 of 6 scenes and unmeasured on five**, not satisfied
on four. The verdict is unchanged because the second conjunct fails on its own: 1 of 6 against
a threshold of 2 of 6. What changed is the reason: tracking is NO-GO on pair F1, with the span
half unmeasured, rather than NO-GO with both halves assessed.

Why this matters to the owner: if a later stage ever finds a second scene above
merge-everything, the tracking verdict would flip to GO on the pair-F1 conjunct alone, and
nobody could then say whether the span conjunct held. Producing the span table (D-4) before
any such run is the cheap insurance. The table and its producer are specified in
`docs/TEST_AND_BENCHMARK_REPORT.md` and `docs/RECONCILIATION.md` §6.

### 2.2 The S6 shared-factor verdict is withheld, and the model rejects the true positive

`docs/VERDICTS.md` said "S6 differential is Rejected by the held-out model", which reads as a
finished verdict. The model does return Rejected on S6 differential, and the *reported* verdict
is withheld behind `ABSOLUTE_MODEL_VALIDATED = false`. Both halves of the registered threshold
fail: S6 differential is not Supported, and the model does Support S3-shared, a carriage case.
Verdict unchanged (NO-GO). Wording corrected so the owner can see that the NO-GO is currently
carried by a model nobody has validated, which is a different problem from a model that was
validated and lost.

## 3. One correction that is exactly one measurement from flipping a capability

**A-1.** The corrected count is 1 of 6; the threshold is 2 of 6. One more scene above
merge-everything turns temporal tracking from NO-GO to GO.

That is not a documentation defect and Stage 1 did not touch it. It is named here because the
owner asked for the near misses, and because the honest reading is: tracking is not "far from"
its threshold, it is one scene from it, on a metric whose trivial baseline (merge everything)
scores 0.472 to 1.000 on the final split by construction. If the owner wants that gap examined, the
question to settle first is whether pair F1 should be the gating metric at all, which is a
threshold decision registered in `docs/ACCEPTANCE_THRESHOLDS.md` and therefore out of scope for
a documentation stage.

## 4. Corrections Stage 1 did not apply

Two measurement defects in `src/experiments/h1/metrics.rs` are real and were not fixed,
because that directory belongs to another agent:

* **E-6** `object_modes` is computed for the first ground-truth object only (337–356), so a
  scene with two bodies reports the mode count of one of them.
* **E-7** `pixel_purity` counts the background label as a class (202–232), so a component that
  covers background scores as pure.

Neither touches an Issue 1 verdict: both feed the H1 experiment report, not the capability
thresholds. They should be fixed by whoever owns that directory, and any H1 number that quotes
mode counts or purity should be read with those two definitions in mind until they are.

## 5. What would change a verdict, and is not in Stage 1's scope

For completeness, the verdicts themselves list what would move them: the drift ambiguity set for
occlusion identity, an evidence channel that survives one global translation for discovery, and
a validated cause-versus-carriage discrimination for the shared factor. Those are Stages 2–7,
not documentation.
