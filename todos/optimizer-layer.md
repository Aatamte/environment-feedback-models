# Optimizer Layer

The analysis/learning layer that closes the feedback loop.

- Learn patterns from traces (what works, what fails, what gets reverted)
- Detect repeated user corrections (same feedback given multiple times = rule candidate)
- Identify tool call sequences that lead to failures
- Feed learned patterns into module generation and agent steering
