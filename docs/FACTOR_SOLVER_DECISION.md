# FACTOR_SOLVER_DECISION.md — status: PENDING (Gate 3)

This document is a placeholder. The common-factor separation step
(`E = L + F + eps`) is **not implemented** in this milestone, and no solver has
been selected. Nothing in the repository produces a low-rank or structured
component, and no snapshot field reports one.

Per the design, the following must be fixed and tested before this module can be
treated as complete:

1. the exact objective function, including the regularisation weights;
2. the exact optimisation algorithm and its update equations;
3. the role of the temporal operator, if any, and how it is estimated or
   constrained;
4. the spatial groups and how they are built from provisional regions;
5. the stopping criterion and the iteration cap;
6. memory and time complexity including the SVD or other dense factorisation,
   which must appear in the reported CPU cost rather than being omitted;
7. behaviour when the identifiability condition fails (report the estimate as
   unresolved and keep alternatives, do not silently return a decomposition);
8. synthetic recovery tests with a known low-rank component and a known local
   component;
9. comparison against a simpler baseline, such as explicit nuisance regression
   where the nuisance is measured, and ordinary low-rank decomposition;
10. evidence that the chosen solver is stable under noise, missing regions and
    temporal dependence.

Until those exist, the honest output is an ambiguity set, which is what the
current code does for identity-level ambiguity only. Shared-factor
disambiguation between units is not attempted.

**A decision that is already fixed** (and enforced in code): individual latent
coordinates are not identifiable from the factorisation alone, so no field may
claim to recover them.
