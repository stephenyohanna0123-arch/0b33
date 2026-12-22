#![cfg(test)]

use crate::{Error, SubscriptionVault, SubscriptionVaultClient};
use soroban_sdk::{
    testutils::{Address as _, Ledger as _, MockAuth, MockAuthInvoke},
    Address, Env, IntoVal, Val, Vec,
};

const T0: u64 = 1_000;
const INITIAL_INTERVAL: u64 = 3_600;

fn setup() -> (
    Env,
    SubscriptionVaultClient<'static>,
    u32,
    Address,
    Address,
) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|ledger| ledger.timestamp = T0);

    let contract_id = env.register(SubscriptionVault, ());
    let client = SubscriptionVaultClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    client.init(&token, &6, &admin, &1_000_000, &86_400);

    let subscriber = Address::generate(&env);
    let merchant = Address::generate(&env);
    let subscription_id = client.create_subscription_with_token(
        &subscriber,
        &merchant,
        &token,
        &1_000_000,
        &INITIAL_INTERVAL,
        &false,
        &None,
        &None,
        &None,
        &None,
    );

    (env, client, subscription_id, subscriber, merchant)
}

fn update_interval_args(
    env: &Env,
    subscription_id: u32,
    subscriber: &Address,
    merchant: &Address,
    interval_seconds: u64,
) -> Vec<Val> {
    let mut args = Vec::new(env);
    args.push_back(subscription_id.into_val(env));
    args.push_back(subscriber.into_val(env));
    args.push_back(merchant.into_val(env));
    args.push_back(interval_seconds.into_val(env));
    args
}

#[test]
fn interval_update_preserves_last_payment_time() {
    let (env, client, subscription_id, subscriber, merchant) = setup();
    let new_interval = INITIAL_INTERVAL * 2;
    client.update_subscription_interval(
        &subscription_id,
        &subscriber,
        &merchant,
        &new_interval,
    );

    let updated = client.get_subscription(&subscription_id);
    assert_eq!(updated.interval_seconds, new_interval);
    assert_eq!(updated.last_payment_timestamp, T0);

    env.ledger()
        .with_mut(|ledger| ledger.timestamp = T0 + INITIAL_INTERVAL);
    assert_eq!(
        client.try_charge_subscription(
            &subscription_id,
            &None::<soroban_sdk::BytesN<32>>,
        ),
        Err(Ok(Error::IntervalNotElapsed))
    );
}

#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn interval_update_requires_merchant_auth() {
    let (env, client, subscription_id, subscriber, merchant) = setup();
    env.mock_auths(&[MockAuth {
        address: &subscriber,
        invoke: &MockAuthInvoke {
            contract: &client.address,
            fn_name: "update_subscription_interval",
            args: update_interval_args(
                &env,
                subscription_id,
                &subscriber,
                &merchant,
                INITIAL_INTERVAL,
            ),
            sub_invokes: &[],
        },
    }]);

    client.update_subscription_interval(
        &subscription_id,
        &subscriber,
        &merchant,
        &INITIAL_INTERVAL,
    );
}

#[test]
#[should_panic(expected = "Error(Auth, InvalidAction)")]
fn interval_update_requires_subscriber_auth() {
    let (env, client, subscription_id, subscriber, merchant) = setup();
    env.mock_auths(&[MockAuth {
        address: &merchant,
        invoke: &MockAuthInvoke {
            contract: &client.address,
            fn_name: "update_subscription_interval",
            args: update_interval_args(
                &env,
                subscription_id,
                &subscriber,
                &merchant,
                INITIAL_INTERVAL * 2,
            ),
            sub_invokes: &[],
        },
    }]);

    client.update_subscription_interval(
        &subscription_id,
        &subscriber,
        &merchant,
        &(INITIAL_INTERVAL * 2),
    );
}

#[test]
fn interval_update_rejects_mismatched_party_and_invalid_interval() {
    let (env, client, subscription_id, subscriber, merchant) = setup();
    let wrong_merchant = Address::generate(&env);

    assert_eq!(
        client.try_update_subscription_interval(
            &subscription_id,
            &subscriber,
            &wrong_merchant,
            &(INITIAL_INTERVAL * 2),
        ),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(
        client.try_update_subscription_interval(
            &subscription_id,
            &subscriber,
            &merchant,
            &59,
        ),
        Err(Ok(Error::InvalidInput))
    );

    let unchanged = client.get_subscription(&subscription_id);
    assert_eq!(unchanged.interval_seconds, INITIAL_INTERVAL);
    assert_eq!(unchanged.last_payment_timestamp, T0);
}
