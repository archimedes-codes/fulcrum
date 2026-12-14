//! `fulcrum-harness-coding` — desktop coding tools, filesystem/shell sandbox,
//! boundary/policy/permission engine, `childproc` process hygiene, interactive
//! flows (`sudo_run`), prompt builder, tool specs, and skills/agents discovery.

pub mod agents;
pub mod boundary;
pub mod childproc;
pub mod definition_permission;
pub mod fs_backend;
pub mod harness;
pub mod hostenv;
pub mod interactive;
pub mod key_helper_runner;
pub mod launch_config;
pub mod permission;
pub mod policy;
pub(crate) mod roots;
pub mod skills;
pub mod tools;
pub mod trust;

#[cfg(test)]
mod source_lints;
