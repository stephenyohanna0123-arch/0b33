# 001 — Oracle-Gated Governance

- **Status:** Accepted
- **Date:** 2026-01-15
- **Deciders:** Protocol maintainers
- **Related:** `contracts/subscription_vault/src/governance.rs`, `contracts/subscription_vault/src/oracle.rs`, `docs/governance_proposals.md`, `docs/oracle_pricing.md`

## Context

The subscription vault exposes a number of privileged operations that materially affect user funds and protocol economics:

- `rotate_admin` — transfers administrative authority.
- `set_protocol_fee` — changes the fee taken on subscriptions.
- `set_oracle_config` — changes oracle sources, staleness windows, and price-feed parameters.

A single admin key controlling these operations is a single point of failure. If the key is compromised, lost, or held by a malicious actor, the attacker can rotate the admin to themselves, raise the protocol fee arbitrarily, or repoint the oracle configuration to a manipulated feed. The last of these is especially dangerous: the vault prices subscriptions using oracle data, so an attacker who controls the oracle configuration can manipulate prices and extract value from users before anyone notices.

We therefore need a governance mechanism that:

1. Requires multiple independent parties to agree before any privileged action executes.
2. Guarantees a window during which users and guardians can observe a pending action and react (e.g., exit positions, raise alarms, or veto).
3. Binds a proposal to the exact contract version and guardian set it was approved under, so that approvals cannot be replayed after an upgrade or a guardian-set change.
4. Remains simple enough to audit and reason about.

## Decision

We adopt an **oracle-gated governance** design combining a weighted guardian quorum with a timelock.

### Weighted guardian quorum

Privileged actions are proposed by guardians and require approval from a weighted quorum of the current guardian set. The quorum threshold is `MIN_QUORUM_BPS = 6700`, i.e. **67%** of total guardian weight. A proposal cannot execute until it has accumulated at least this weight.

Each guardian's approval is recorded against a per-guardian vote nonce, preventing double-voting and replay of a guardian's signature across proposals.

### Timelock with ETA enforcement

Even after quorum is reached, a proposal does not execute immediately. It must wait until its ETA (earliest time of execution), which is at least `DEFAULT_MIN_TIMELOCK_DELAY = 2 days` after approval, and never less than `MIN_TIMELOCK_DELAY_FLOOR`. Execution before the ETA is rejected. This gives users and guardians a mandatory observation window.

### Versioning and binding

- **Guardian-set versioning:** Each change to the guardian set increments a version counter. Proposals record the guardian-set version they were approved under; a proposal approved under an older version cannot execute against a newer set without re-approval.
- **Contract-version binding:** Proposals are bound to the contract version they target. An upgrade invalidates in-flight proposals that were approved against a previous version, preventing stale approvals from being applied to new code.

Together these properties ensure that an approval is valid only for the exact configuration and code it was granted for.

## Alternatives considered

### Simple admin-only pattern

A single admin key (or a small set of admin keys with no quorum) is the simplest design and has the lowest latency. It was rejected because it concentrates all privileged authority in one key. A single compromise — phishing, leaked key, or a malicious operator — is sufficient to rotate the admin, change fees, or repoint the oracle. There is no observation window and no second party to catch a bad action. This is unacceptable for operations that directly affect user funds.

### Plain multisig without timelock

A multisig (e.g., m-of-n signatures) removes the single-key risk but executes immediately once signatures are collected. It was rejected because it provides no reaction window: a compromised or colluding majority can drain or repoint the protocol in a single transaction before users or other stakeholders can respond. The timelock is what converts a majority approval into a *reviewable* action. Without it, the quorum only protects against a single key, not against a fast-moving attack by a quorum.

### Pure token voting

Token-weighted voting is a common governance pattern but was rejected for this contract because:

- It is vulnerable to flash-loan and vote-buying attacks, where an attacker temporarily acquires voting weight to pass a proposal.
- It introduces a large, slow-moving governance surface (proposal creation, delegation, vote counting) that is disproportionate to the small set of privileged operations the vault exposes.
- It does not naturally provide the guardian-set versioning and contract-version binding we need; those would have to be layered on top.

A curated guardian set with weighted quorum is smaller, easier to audit, and better suited to a protocol with a narrow set of high-impact admin actions.

## Consequences

### Positive

- No single key can perform privileged actions; a quorum of independent guardians is required.
- Every privileged action is observable for at least the timelock delay before it takes effect, giving users and guardians time to react.
- Approvals are bound to the guardian set and contract version they were granted under, eliminating replay and stale-approval risks.
- The design is small and auditable: quorum accounting, vote nonces, ETA checks, and version checks are the entire mechanism.

### Negative / costs

- **Latency:** Governance actions cannot be instantaneous. Rotating an admin or changing a fee takes at least the timelock delay plus the time to collect quorum. This is a deliberate trade-off; emergency paths (see below) must be designed carefully so they do not reintroduce the single-key risk.
- **Guardian management burden:** The guardian set must be maintained — adding/removing guardians, rotating keys, and incrementing the guardian-set version. Losing too many guardians can stall governance; the quorum threshold must be set with this in mind.
- **Monitoring requirement:** Because actions are delayed rather than blocked, someone must actually watch pending proposals. We rely on off-chain monitoring and alerting on proposal creation and ETA approach.
- **Emergency stop:** A timelock is the wrong tool for an active exploit. We need a separate, tightly scoped emergency-stop mechanism (e.g., pausing privileged operations) that is itself governed and auditable, and we must ensure it cannot be used to bypass the quorum/timelock for normal operations.

## References

- `contracts/subscription_vault/src/governance.rs` — quorum accounting, vote nonces, timelock/ETA enforcement, guardian-set and contract-version binding.
- `contracts/subscription_vault/src/oracle.rs` — oracle configuration and price handling that governance protects.
- `docs/governance_proposals.md` — proposal lifecycle and operational guidance.
- `docs/oracle_pricing.md` — oracle pricing model and manipulation considerations.