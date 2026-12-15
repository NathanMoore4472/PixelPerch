//! My tools: the user's own tools on the island. Each is described by a JSON
//! file in a folder (`widgets\`); its live status is written there by the
//! tool (`status\`) or fetched while the tab is open. The files are the same
//! as the standalone Island app's, so both can share one folder.

pub mod model;
pub mod panel;
pub mod run;

pub use run::News;
