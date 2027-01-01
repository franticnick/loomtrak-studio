//! Music-semantic `AgentSession` tool implementations, grouped by domain.
//!
//! Each submodule adds a focused set of inherent methods to `AgentSession`
//! (supplied to `call_tool` by [`crate::agent_api::AgentSession::call_tool`]).

mod arrangement;
mod compose;
mod compose_analysis;
mod ext;
mod gen_common;
mod generators;
mod guide;
mod inspect;
mod instruments;
mod layers;
mod motif;
mod music;
mod routing;
mod sampling;
mod song;
#[cfg(test)]
mod test_support;
mod theory;
