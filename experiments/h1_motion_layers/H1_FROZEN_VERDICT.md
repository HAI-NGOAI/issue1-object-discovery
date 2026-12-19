# H1 frozen test-seed verdict

Frozen at commit `f3dc1b0a75c666f858a092c9922d4056f30bbf9f`, config
`experiments/h1_motion_layers/config.toml` sha256
`d620b30c34e94bc29e353b47dfca3fc9a64f5ef86168b48bc30cbaae54459e29`, criterion and seed set in
`H1_PROTOCOL.md` Amendment v10, seeds 101, 103, 107, 109, 113, 127, 131, 137, 139, 149.

Pre-flight, all seven passed: clean tree at the frozen commit; fmt clean; build --release clean;
cargo test --release 231 passed, 2 ignored, 0 failed, plus gate1 4, gate2 7, identifiability 6,
input_contract 5; config hashes re-verified; frozen seed list present and hashed; output directory
absent before the run; leakage re-read (truth reaches inference only in the oracle condition, by
design and reported separately).

## Verdict: H1-A GO on the frozen criterion

Ten of ten seeds meet every per-seed item, against a requirement of seven.

| seed | coverage | purity | recall | base recall | FMR | frag cand | frag base | largest mode share |
|---|---|---|---|---|---|---|---|---|
| 101 | 0.937 | 0.915 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.937 |
| 103 | 0.938 | 0.916 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.938 |
| 107 | 0.934 | 0.916 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.934 |
| 109 | 0.938 | 0.914 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.938 |
| 113 | 0.928 | 0.916 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.928 |
| 127 | 0.939 | 0.916 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.939 |
| 131 | 0.939 | 0.918 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.939 |
| 137 | 0.952 | 0.918 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.952 |
| 139 | 0.931 | 0.917 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.931 |
| 149 | 0.942 | 0.918 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.942 |
| mean | 0.938 | 0.916 | 1.000 | 1.000 | 0.000 | 1.00 | 0.00 | 0.938 |

Coverage >= 0.8 (min 0.928), purity >= 0.8 (min 0.914), recall >= baseline - 0.05 (1.000 against
1.000), FMR <= 0.2 (0.000), stability >= 7 of 10 (10 of 10).

H1-A oracle, ten seeds: coverage 0.911, purity 0.950, recall 1.000, FMR 0.000, fragmentation 1.00.

## The fragmentation column, and why it is not a reduction figure

`mean_fragmentation` counts the components that overlap a ground-truth object above the IoU
threshold. One is unfragmented, higher is worse, and zero means no component reached the threshold
at all. On these scenes the SLIC baseline reaches 0.00 because it covers only 8.8 per cent of the
foreground (140 tiny components, object recall 0.086), not because it is unfragmented. The
candidate's 1.00 means exactly one component covers the body.

A reduction ratio against the baseline is therefore undefined here (zero denominator), and none is
reported. What the column says plainly: the candidate leaves the body in one component on every
seed, and the baseline never covers the body well enough to be compared. The owner's frozen wording
does not include the earlier 50 per cent reduction clause, so nothing in the verdict turns on this
number; it is reported because it is the quantity the experiment exists to measure.

## Other scenarios, same frozen run, not part of the H1-A criterion

| scenario | coverage | purity | recall | FMR | modes |
|---|---|---|---|---|---|
| h1-b1 | 0.970 | 0.966 | 1.000 | 0.001 | 2 |
| h1-b2 | 0.986 | 0.962 | 0.994 | 0.973 | 2 |
| h1-c | 0.859 | 0.942 | 0.999 | 0.000 | 2 |
| h1-d1 | 0.982 | 0.947 | 1.000 | 0.000 | 2 |
| h1-d2 | 0.983 | 0.766 | 0.999 | 0.000 | 2 |
| h1-e | 0.533 | 0.954 | 0.999 | 0.000 | 2 |

H1-B2 is the abstention control, two objects with identical motion and no reliable visual boundary,
and its false merge rate of 0.973 is the expected failure: the system merges them instead of
abstaining. H1-E's coverage of 0.533 is the deformation case, where a rigid motion layer does not
describe the surface.

## What this verdict does and does not establish

It establishes that on the H1 synthetic scenes at 160x120, rendered by this repository's own
renderer, the H1-A surface is discovered as one unit with coverage 0.938, purity 0.916, no loss of
foreground recall and no false merges, on all ten frozen seeds.

It does not establish anything about real video, shadows, reflections, full occlusion, non-rigid
motion beyond H1-E's measured 0.533 coverage, camera scenes beyond H1-D, the main pipeline, or any
scene outside the seven H1 scenarios. It does not revive the fragmentation-versus-baseline claim,
which is undefined on this baseline. H1-B2 remains a measured failure of abstention and is not
covered by this verdict.

## Reproduction

```
for sc in h1-a h1-b1 h1-b2 h1-c h1-d1 h1-d2 h1-e; do
  ./target/release/issue1 h1-run --scenario $sc --flow estimated --split test \
    --config experiments/h1_motion_layers/config.toml --output out/frozen/$sc
done
./target/release/issue1 h1-run --scenario h1-a --flow oracle --split test \
  --config experiments/h1_motion_layers/config.toml --output out/frozen/h1-a-oracle
```

Outputs at `out/frozen/`, one `h1_<scenario>_<flow>.json` per scenario holding ten seed records.
