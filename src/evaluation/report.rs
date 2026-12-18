//! Human-readable benchmark report.

use crate::evaluation::metrics::S1Report;
use crate::pipeline::runner::RunSummary;

#[derive(Debug, Clone)]
pub struct SeedResult {
    pub seed: u64,
    pub summary: RunSummary,
    pub metrics: S1Report,
}

pub fn render_markdown(results: &[SeedResult], machine: &crate::logging::MachineInfo) -> String {
    let mut out = String::new();
    out.push_str("# Issue 1 — S1 diagnostic benchmark\n\n");
    out.push_str(
        "Diagnostics only. No pass/fail thresholds are registered for this milestone.\n\n",
    );
    out.push_str(&format!(
        "Machine: {} / {} / {} logical cores / {} MB RAM / {}\n\n",
        machine.cpu_model, machine.os, machine.logical_cores, machine.mem_total_mb, machine.rustc
    ));
    out.push_str("| seed | frames | windows | regions (mean) | tracks (mean) | mean unit IoU | min unit IoU | pure tracks | total ms | fps |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|---|\n");
    for r in results {
        out.push_str(&format!(
            "| {} | {} | {} | {:.1} | {:.1} | {:.3} | {:.3} | {} | {:.0} | {:.1} |\n",
            r.seed,
            r.summary.frames,
            r.summary.windows,
            r.metrics.mean_region_count,
            r.metrics.mean_track_count,
            r.metrics.mean_unit_iou,
            r.metrics.min_unit_iou,
            r.metrics
                .pure_track_fraction
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "n/a".to_string()),
            r.summary.total_ms,
            r.summary.frames as f64 / (r.summary.total_ms / 1000.0).max(1e-9)
        ));
    }
    out.push_str("\n## Per-stage cost (last run)\n\n");
    if let Some(r) = results.last() {
        let t = &r.summary.timings;
        out.push_str(&format!(
            "- segmentation: {:.1} ms\n- alternative segmentation: {:.1} ms\n- features: {:.1} ms\n- flow: {:.1} ms\n- ego-motion: {:.1} ms\n- residual: {:.1} ms\n- regions: {:.1} ms\n- tracking: {:.1} ms\n- change: {:.1} ms\n- graph: {:.1} ms\n- overlay: {:.1} ms\n- total: {:.1} ms\n",
            t.segmentation_ms,
            t.alternative_segmentation_ms,
            t.features_ms,
            t.flow_ms,
            t.ego_motion_ms,
            t.residual_ms,
            t.regions_ms,
            t.tracking_ms,
            t.change_ms,
            t.graph_ms,
            t.overlay_ms,
            t.total_ms
        ));
    }
    out.push_str("\n## Notes\n\n");
    for n in results
        .first()
        .map(|r| r.metrics.notes.clone())
        .unwrap_or_default()
    {
        out.push_str(&format!("- {n}\n"));
    }
    out
}
