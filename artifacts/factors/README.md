# artifacts/factors — common-factor separation evidence

90 cases (9 families x 5 seeds), 35 pass, 55 fail under the registered rule.

Files:

- `identifiability_table.md` — the results table (per scenario, per method, per case, and the diagnostics).
- `identifiability_results.json` — the same data, machine readable, with the exact configuration.
- `factors_config.toml` — the configuration that produced these numbers.
- `complexity_table.md` / `complexity.json` — measured SVD, operator, per-iteration and memory costs (§6.6).
- `machine.json` — machine, OS, core count and rustc used for the measurement.

Reproduce:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --release factors::bench -- --nocapture
```

The selected solver is the only method that reports a `factor_status`; the baselines have no identifiability diagnostics and are reported for comparison only.
