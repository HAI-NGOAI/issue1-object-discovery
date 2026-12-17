//! Region proposals, descriptors and region adjacency.
//!
//! A region is a computational proposal with no semantic content. These
//! descriptors are the evidence a later stage reasons over; none of them is an
//! object hypothesis by itself.

pub mod adjacency;
pub mod descriptor;
pub mod proposal;

pub use adjacency::{Adjacency, AdjacencyEdge};
pub use descriptor::{RegionDescriptor, Visibility};
pub use proposal::{BBox, RegionProposal};
