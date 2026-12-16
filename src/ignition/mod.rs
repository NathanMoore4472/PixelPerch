//! Ignition (fork): a hub for Inductive Automation's Ignition. The gateway's
//! trial time counting down, and buttons to the Designer (switching to it
//! when it is open, else opening the Designer Launcher), the gateway's page
//! and the live Perspective project. The gateway and project in use are
//! `[ignition]` in config.toml; the tab's Gateways and Starred lists set
//! them, from the Designer Launcher's gateways, open Designers and pasted
//! addresses.

pub mod gateways;
pub mod model;
pub mod panel;
pub mod run;

pub use run::News;
