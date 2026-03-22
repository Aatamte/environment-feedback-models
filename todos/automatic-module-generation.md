# Automatic Module Generation

- Analyze traces to find recurring issues
- Generate `.efms/modules/` checks from learned patterns
- Example: agent uses `unwrap()` 3 times, user corrects each time → generate a no-unwrap module
- Produced by the optimizer layer, consumed by `efms test`
