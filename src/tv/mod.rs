//! Television mode: the computer as the patch generator, the USB pattern pack, the live white-balance meter, picture
//! guidance from the library, and (dry-run only in this build) network control through the safe-change engine.
//! Numbers and per-brand facts are in `data/tv.toml` and `data/patterns.toml`.

pub mod brands;
pub mod config;
pub mod guide;
pub mod link;
pub mod live;
pub mod patterns;
pub mod session;
pub mod wb;
pub mod writer;
