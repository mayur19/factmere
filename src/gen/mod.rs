//! Seeded generators: input graphs, rule programs and update streams.
//! Same seed and profile always give byte-identical data. See
//! docs/TESTING.md §3 for the shapes and why they were chosen.

pub mod rng;
pub mod stream;
pub mod workloads;

pub use rng::Rng;
pub use stream::StreamGen;
pub use workloads::{build, Profile, Workload, WORKLOADS};
