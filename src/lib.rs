//! Interactive dependency updater for npm, pnpm, yarn and bun.

pub mod answers;
pub mod build_commands;
pub mod build_rows;
pub mod changelog_file;
pub mod colors;
pub mod config;
pub mod detector;
pub mod fetcher;
pub mod hooks;
pub mod http;
pub mod json;
pub mod markdown;
pub mod packument;
pub mod registry;
pub mod run;
pub mod schemas;
pub mod services;
pub mod types;
pub mod ui;
pub mod utils;
pub mod versions;
