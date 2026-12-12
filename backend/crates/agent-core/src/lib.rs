//! `agent-core` — shared brain of the browser agent (Part 3 §12 design rule):
//! agent loop, LLM auto-switcher, TOON encoder, redaction and safety policy.
//! The laptop daemon wraps it with a WebSocket gateway; the Android app
//! mirrors the same contract in Kotlin.

pub mod agent;
pub mod llm;
pub mod policy;
pub mod prompt;
pub mod protocol;
pub mod redact;
pub mod toon;
pub mod vision;

pub use agent::{
    Agent, AgentConfig, Driver, DriverError, Ledger, Outcome, SessionInfo, SessionUpdate,
    StepRecord,
};
