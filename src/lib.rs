//! Dog Accessory Visualizer: makers draw leash/collar templates from simple
//! shapes; customers try color combinations on them.
//!
//! `models` and `render` are pure (no files, database or web code) so they
//! stay easy to test, the same rule as Munchiko Calendar's core. `db` is the
//! only module that knows SQL; `web` is the Axum app.

pub mod db;
pub mod demo;
pub mod models;
pub mod render;
pub mod web;
