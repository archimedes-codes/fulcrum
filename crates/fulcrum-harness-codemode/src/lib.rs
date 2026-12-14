//! Embedded JS engine for the codemode tool — the QuickJS sandbox (ADR 0089).

pub mod bridge;
pub mod engine;

pub use bridge::{
    callable_specs_with, exec_codemode, interactive_args, matches_query, CodemodeGateOutcome,
    CodemodeHost, CodemodeMcpTool,
};
pub use engine::{race_turn, CodemodeEngine, EngineError, EngineLimits, ScriptEnd};
