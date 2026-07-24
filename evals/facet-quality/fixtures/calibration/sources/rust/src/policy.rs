pub const DEFAULT_RETRIES: u32 = 3;

pub struct RetryPolicy {
    pub retries: u32,
    pub base_millis: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self { retries: DEFAULT_RETRIES, base_millis: 250 }
    }
}

impl RetryPolicy {
    /// Attempt zero does not wait; later delays are capped at four seconds.
    pub fn delay_millis(&self, attempt: u32) -> u64 {
        if attempt == 0 { return 0; }
        self.base_millis.saturating_mul(1 << (attempt - 1).min(4)).min(4_000)
    }
}

pub fn resolve_retries(config: Option<u32>, env: Option<&str>) -> Result<u32, std::num::ParseIntError> {
    match env {
        Some(value) => value.parse(),
        None => Ok(config.unwrap_or(DEFAULT_RETRIES)),
    }
}

pub fn parse_mode(value: Option<&str>) -> Result<&str, String> {
    match value {
        None => Ok("safe"),
        Some("safe" | "fast") => Ok(value.unwrap()),
        Some(other) => Err(format!("unknown mode: {other}")),
    }
}
