//! Tests for the `usage_enabled` flag on subscriptions (issue #739).
//!
//! Usage-based billing is not implemented yet, but `usage_enabled` is part of
//! the public [`Subscription`] record: it is supplied at creation time and must
//! round-trip through storage unchanged. These tests pin that guarantee so the
//! flag cannot silently stop being persisted before the billing logic lands.
//!
//! Covered:
//! - `usage_enabled = false` (the default) is stored and returned verbatim.
//! - `usage_enabled = true` is stored and returned verbatim.
//! - the bit survives at the storage layer (`DataKey::Sub(id)`), not only in
//!   the decoded query result.

use crate::types::DataKey;
use crate::{Subscription, SubscriptionVault, SubscriptionVaultClient};
use soroban_sdk::testutils::Address as _;
use soroban_sdk::{Address, Env, Symbol};

const AMOUNT: i128 = 1_000_000;
const INTERVAL: u64 = 30 * 24 * 60 * 60;
const MIN_TOPUP: i128 = 1;
const GRACE: u64 = 7 * 24 * 60 * 60;

fn setup() -> (Env, Address, SubscriptionVaultClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(SubscriptionVault, ());
    let client = SubscriptionVaultClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    client.init(&token, &6, &admin, &MIN_TOPUP, &GRACE);

    (env, contract_id, client)
}

/// Creates a subscription with an explicit `usage_enabled` flag and no
/// auxiliary options, returning the allocated subscription ID.
fn create(
    client: &SubscriptionVaultClient,
    subscriber: &Address,
    merchant: &Address,
    usage_enabled: bool,
) -> u32 {
    client.create_subscription(
        subscriber,
        merchant,
        &AMOUNT,
        &INTERVAL,
        &usage_enabled,
        &None::<i128>,   // lifetime_cap
        &None::<u64>,    // expires_at
        &None::<u32>,    // expires_at_ledger
        &None::<Symbol>, // sub_account_label
        &false,          // proration_enabled
    )
}

/// Reads the raw record straight out of persistent storage.
fn read_stored(env: &Env, contract_id: &Address, id: u32) -> Subscription {
    env.as_contract(contract_id, || {
        env.storage()
            .persistent()
            .get(&DataKey::Sub(id))
            .expect("subscription record must exist")
    })
}

#[test]
fn usage_enabled_false_is_stored_and_returned() {
    let (env, contract_id, client) = setup();
    let subscriber = Address::generate(&env);
    let merchant = Address::generate(&env);

    let id = create(&client, &subscriber, &merchant, false);

    let returned = client.get_subscription(&id);
    assert!(
        !returned.usage_enabled,
        "usage_enabled must be false when created with false"
    );

    let stored = read_stored(&env, &contract_id, id);
    assert!(
        !stored.usage_enabled,
        "usage_enabled must be persisted as false at DataKey::Sub(id)"
    );
}

#[test]
fn usage_enabled_true_is_stored_and_returned() {
    let (env, contract_id, client) = setup();
    let subscriber = Address::generate(&env);
    let merchant = Address::generate(&env);

    // A usage-enabled subscription can only be created once limits are
    // registered for the ID that is about to be allocated. The counter starts
    // at 0, so pre-configure ID 0.
    client.configure_usage_limits(
        &merchant,
        &0u32,
        &Some(10u32),   // rate_limit_max_calls
        &3600u64,       // rate_window_secs
        &10u64,         // burst_min_interval_secs
        &Some(100i128), // usage_cap_units
    );

    let id = create(&client, &subscriber, &merchant, true);
    assert_eq!(id, 0, "the first subscription is assigned ID 0");

    let returned = client.get_subscription(&id);
    assert!(
        returned.usage_enabled,
        "usage_enabled must be true when created with true"
    );

    let stored = read_stored(&env, &contract_id, id);
    assert!(
        stored.usage_enabled,
        "usage_enabled must be persisted as true at DataKey::Sub(id)"
    );
}
