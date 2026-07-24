from dataclasses import dataclass

DEFAULT_RETRIES = 3

@dataclass(frozen=True)
class RetryPolicy:
    retries: int = DEFAULT_RETRIES
    backoff_seconds: float = 0.25

    def delay(self, attempt: int) -> float:
        """Return capped exponential delay; attempt zero has no delay."""
        if attempt <= 0:
            return 0.0
        return min(self.backoff_seconds * (2 ** (attempt - 1)), 4.0)


def resolve_retries(config: dict[str, int], env: dict[str, str]) -> int:
    """Environment overrides config, which overrides the module default."""
    if "APP_RETRIES" in env:
        return int(env["APP_RETRIES"])
    return config.get("retries", DEFAULT_RETRIES)


def parse_mode(value: str | None) -> str:
    """Missing mode is safe; unknown explicit modes are rejected."""
    if value is None:
        return "safe"
    if value not in {"safe", "fast"}:
        raise ValueError(f"unknown mode: {value}")
    return value
