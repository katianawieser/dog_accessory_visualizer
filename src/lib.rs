//! Dog Accessory Visualizer: makers draw leash/collar templates from simple
//! shapes; customers try color combinations on them.
//!
//! `models` and `render` are pure (no files, database or web code) so they
//! stay easy to test, the same rule as Munchiko Calendar's core. `db` is the
//! only module that knows SQL; `web` is the Axum app.
//!
//! `photos` and `photo_colors` are copied from Munchiko Calendar (each file
//! says from where, and what changed); `material` is this project's own use
//! of them.

pub mod component_rows;
pub mod components;
pub mod db;
pub mod demo;
pub mod designs;
pub mod editing;
#[cfg(test)]
pub mod fixtures;
pub mod material;
pub mod models;
pub mod photo_colors;
pub mod photos;
pub mod render;
pub mod starters;
pub mod trying;
pub mod web;
