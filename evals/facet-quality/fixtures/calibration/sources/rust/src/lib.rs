mod policy;
pub use policy::{resolve_retries, RetryPolicy};

pub mod metrics {
    pub struct RetryPolicyMetrics;
    impl RetryPolicyMetrics {
        pub fn record(retries: u32) -> String {
            format!("retry.count={retries}")
        }
    }
}
