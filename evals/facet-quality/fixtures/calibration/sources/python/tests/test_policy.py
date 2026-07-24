from app.policy import RetryPolicy, parse_mode, resolve_retries


def test_delay_is_capped() -> None:
    assert RetryPolicy().delay(10) == 4.0


def test_environment_wins() -> None:
    assert resolve_retries({"retries": 5}, {"APP_RETRIES": "7"}) == 7


def test_missing_mode_is_safe() -> None:
    assert parse_mode(None) == "safe"
