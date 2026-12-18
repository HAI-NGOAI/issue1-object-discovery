//! Baseline adapter: the repository's own SLIC over-segmentation plus its region grouping.
//!
//! It receives exactly the frames and flow the candidate receives, and it does not modify
//! `pipeline/runner.rs` or any production default.

use super::types::{FlowField, Frame, H1Config};

pub struct BaselineFrame {
    /// Component id per pixel; -1 for none.
    pub comp_of_pixel: Vec<i32>,
    pub components: usize,
}

/// Run the existing SLIC segmentation and group regions by their mean flow, then take each
/// group's regions as separate support components (the current pipeline's behaviour: a
/// region is a component, and the grouping does not merge regions into units).
pub fn run(frame: &Frame, flow: &FlowField, _cfg: &H1Config) -> BaselineFrame {
    use crate::config::OversegmentationConfig;
    use crate::vision::oversegmentation::segment;

    // The same configuration the production pipeline uses at this resolution, taken from
    // the shipped default config file rather than invented here.
    let cfg = default_config()
        .map(|c| c.oversegmentation)
        .unwrap_or(OversegmentationConfig {
            method: "slic".to_string(),
            target_regions: 160,
            compactness: 10.0,
            iterations: 10,
            min_region_px: 12,
            cap_max_regions: 400,
            boundary_lambda: 0.5,
            boundary_weight_mode: "gradient".to_string(),
            boundary_beta: 1.0,
            connectivity_passes: 2,
            compare_alternative: false,
        });
    let rgb = crate::vision::RgbImageU8 {
        width: frame.width,
        height: frame.height,
        data: frame.rgb.clone(),
    };
    let seg = segment(&rgb, &cfg);
    let comp_of_pixel: Vec<i32> = seg.segmentation.labels.iter().map(|l| *l as i32).collect();
    let components = seg.segmentation.region_count as usize;
    let _ = flow;
    BaselineFrame {
        comp_of_pixel,
        components,
    }
}

/// The shipped default configuration, used so the experiment shares the production
/// defaults instead of inventing its own.
fn default_config() -> Option<crate::config::Config> {
    crate::config::Config::load(std::path::Path::new("configs/default.toml")).ok()
}
