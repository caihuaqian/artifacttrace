export const DEFAULT_RETRIES = 3

export interface RetryConfig {
  retries?: number
}

export class RetryPolicy {
  constructor(
    readonly retries = DEFAULT_RETRIES,
    readonly baseMs = 250,
  ) {}

  /** Attempt zero does not wait; later delays are capped at four seconds. */
  delayMs(attempt: number): number {
    if (attempt <= 0) return 0
    return Math.min(this.baseMs * 2 ** (attempt - 1), 4_000)
  }
}

export function resolveRetries(config: RetryConfig, env: Record<string, string | undefined>): number {
  const override = env.APP_RETRIES
  return override === undefined ? (config.retries ?? DEFAULT_RETRIES) : Number.parseInt(override, 10)
}

export function parseMode(value?: string): "safe" | "fast" {
  if (value === undefined) return "safe"
  if (value !== "safe" && value !== "fast") throw new Error(`unknown mode: ${value}`)
  return value
}
