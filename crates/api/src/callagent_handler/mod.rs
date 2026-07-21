//! CallAgent Handler Main Module
//!
//! Exports handler structs and init functions.

use std::sync::Arc;

mod callagent_impl;
mod event_handler_impl;
mod queue_handler_impl;

// Re-export handler structs
pub use callagent_impl::ApiCallAgentHandler;
pub use event_handler_impl::ApiExternalAgentEventHandler;
pub use event_handler_impl::build_external_agents_list;
pub use queue_handler_impl::ApiExternalAgentQueueNextHandler;

/// Initialize the CallAgent handler
pub fn init_call_agent_handler() {
    let handler = Arc::new(ApiCallAgentHandler);
    artifacttrace_executor::set_call_agent_handler(handler);
    tracing::info!("CallAgent handler initialized");
}

/// Initialize the ExternalAgent event handler
pub fn init_external_agent_event_handler() {
    let handler = Arc::new(ApiExternalAgentEventHandler);
    artifacttrace_executor::set_external_agent_event_handler(handler);
    tracing::info!("ExternalAgent event handler initialized");
}

/// Initialize the ExternalAgent queue next handler
pub fn init_external_agent_queue_next_handler() {
    let handler = Arc::new(ApiExternalAgentQueueNextHandler);
    artifacttrace_executor::set_external_agent_queue_next_handler(handler);
    tracing::info!("ExternalAgent queue next handler initialized");
}