from .policy import RetryPolicy

class Worker:
    def __init__(self, policy: RetryPolicy) -> None:
        self.policy = policy

    def next_delay(self, attempt: int) -> float:
        return self.policy.delay(attempt)

class RetryPolicyMetrics:
    """A similarly named metrics helper, not the retry policy."""
    def record(self, retries: int) -> str:
        return f"retry.count={retries}"
