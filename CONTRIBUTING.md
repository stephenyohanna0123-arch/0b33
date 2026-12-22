# Contributing to Stellabill Contracts

## License

This project is licensed under the terms in the [`LICENSE`](LICENSE) file. By submitting a contribution (e.g. a pull request), you agree that your contribution is provided under the same license terms.

## Running Tests

`cargo test` is the canonical test runner for this repository. Run it from the workspace root (or from a specific crate directory to scope the run):

```bash
cargo test
```

> Note: the legacy `run_test.sh` script has been removed to avoid confusion about which script is canonical. Use `cargo test` instead.

For documentation of the helper scripts in `scripts/` (such as the error table generator), see [`scripts/README.md`](scripts/README.md).

## Event Emit Ordering Convention

**CRITICAL SECURITY REQUIREMENT**: All events MUST be emitted AFTER state has been written and is durable. This prevents indexer double-counting under partial-failure scenarios.

### Rule

Always follow this pattern:
1. **Checks**: Validate all preconditions
2. **Effects**: Write all state mutations (storage writes, balance updates, etc.)
3. **Events**: Emit events only after state is durable

### Correct Pattern

```rust
// ✅ CORRECT: State written first, then event emitted
write_subscription(env, subscription_id, &sub);
env.storage().instance().set(&key, &value);

env.events().publish(
    (Symbol::new(env, "event_name"), subscription_id),
    Event { /* ... */ },
);
```

### Incorrect Pattern

```rust
// ❌ INCORRECT: Event emitted before state is written
env.events().publish(
    (Symbol::new(env, "event_name"), subscription_id),
    Event { /* ... */ },
);
write_subscription(env, subscription_id, &sub);
```

### Why This Matters

If an event is emitted before state is written and the transaction fails after event emission but before state persistence:
- The event is visible to indexers
- The state change never occurred
- Indexers will double-count or have inconsistent state
- This can lead to incorrect accounting and financial discrepancies

### Implementation Guidelines

1. **Batch operations**: Ensure all state writes complete before any events in the batch
2. **Cross-module events**: When multiple modules are involved, ensure the final state write happens before any cross-module events
3. **Panicking write paths**: If a write panics, no event should have been emitted yet (follows naturally from this convention)
4. **Temporary storage**: If you need to emit an event based on data that would be overwritten, store the event data in a temporary variable before the state write, then emit after

### Examples

#### Storing Event Data for Later Emission

```rust
let should_emit_fee_event = if fee_amount > 0 {
    if let Some(ref treasury) = treasury_opt {
        credit_merchant_balance_for_token(env, treasury, &token, fee_amount)?;
        Some((treasury.clone(), fee_amount))
    } else {
        None
    }
} else {
    None
};

write_subscription(env, subscription_id, &sub);

// Emit after state is written
if let Some((treasury, fee)) = should_emit_fee_event {
    env.events().publish(
        (Symbol::new(env, "protocol_fee_charged"), subscription_id),
        ProtocolFeeChargedEvent {
            subscription_id,
            fee_amount: fee,
            treasury,
            // ...
        },
    );
}
```

### Enforcement

This convention is enforced through:
- Code review
- Automated linting (see `contracts/subscription_vault/tests/emit_ordering_test.rs`)
- Integration tests that verify event ordering

When adding new code that emits events, always ensure events are emitted after all state mutations are complete.

## Error Table Generator

The error table in `docs/errors.md` is generated from the `Error` enum in `contracts/subscription_vault/src/types.rs` by `scripts/generate_error_table.py`. Do not edit `docs/errors.md` by hand.

### When Adding or Changing an Error Variant

If you add or change any `Error` variant in `contracts/subscription_vault/src/types.rs`, you must:

1. Add the variant to the `REMEDIATION` map in `scripts/generate_error_table.py` (with its remediation guidance).
2. Run the generator to regenerate the table:

   ```bash
   python scripts/generate_error_table.py
   ```

3. Commit the regenerated `docs/errors.md` alongside your code change.

### CI Enforcement

- CI runs `python scripts/generate_error_table.py --check` and fails if the table in `docs/errors.md` is stale or if any error variant is undocumented.
- In write mode (without `--check`), the script exits non-zero when a variant is missing from the `REMEDIATION` map, so a forgotten entry is caught locally as well.
