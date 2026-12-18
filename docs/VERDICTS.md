# Final verdicts

Thresholds were registered in `docs/ACCEPTANCE_THRESHOLDS.md` at 2026-12-18 09:27 EET, before
the final split was executed. The numbers below are from that single final run.

| Capability | Threshold | Measured on final split | Verdict |
|---|---|---|---|
| Temporal tracking | trajectory span >= 0.8 of run in >= 4/6 scenes **and** pair F1 above merge-everything in >= 2/6 | spans hold (mean span equals the run length on S1), but pair F1 is below merge-everything in **0 of 6** scenes | **NO-GO** |
| Occlusion identity recovery | >= 0.5 of visibility gaps recovered by the same track | S4: 0 of 1 gap by the same track, 1 by a different track | **NO-GO** |
| Physical-unit discovery | ARI >= 0.5 in >= 2/6 scenes, both conditions | ARI >= 0.5 in **1 of 12** scene-condition pairs (S4 differential 0.757) | **NO-GO** |
| Hierarchical organisation | >= 0.5 precision and recall of parent links | no metric computed; records reach the snapshot and are consumed by the S6 check | **NO-GO (unmeasured)** |
| Shared-factor recovery | Supported on S6 differential and not Supported on the platform-carriage controls | S6 differential is Rejected by the held-out model; the model supports S3-shared, a carriage case | **NO-GO** |
| Overall Issue 1 | every claimed capability GO | no capability is GO | **NO-GO** |

## What the NO-GOs mean

They are not statements that nothing works. What works and is measured:

* The system runs end to end on raw frames, deterministically, with every threshold in versioned
  config, and every reasoning stage reaches the product snapshot.
* Temporal evidence is represented properly: trajectories with separate channels, dormant-track
  prediction, motion-consistency gating. That work moved four scenarios' pair F1 up by 0.08 to
  0.26.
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
