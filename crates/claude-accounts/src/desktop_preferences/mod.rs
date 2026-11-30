//! SPEC-0010 engine: explicit projection of Claude Desktop preferences between
//! isolated profiles. Backend only — no Tauri commands and no frontend wiring.
pub mod apply;
pub mod projection;
pub mod registry;
pub mod store;
pub mod undo;
