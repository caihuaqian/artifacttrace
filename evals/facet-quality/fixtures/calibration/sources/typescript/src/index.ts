export { RetryPolicy, resolveRetries } from "./policy"
export type { RetryConfig } from "./policy"

export class RetryPolicyMetrics {
  static record(retries: number): string {
    return `retry.count=${retries}`
  }
}
