//! The build script's own tests.
//!
//! Cargo compiles a build script and runs it, but does not run the unit tests
//! inside it. This target compiles `build.rs` as a module, where `cfg(test)`
//! is set, so that `cargo test -p cyclonedds-rust-sys` runs them.
#![allow(dead_code)]

#[path = "../build.rs"]
mod build;
