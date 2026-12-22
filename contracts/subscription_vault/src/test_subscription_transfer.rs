#![cfg(test)]

use crate::{SubscriptionVault, SubscriptionVaultClient};
use crate::types::{Error, SubscriptionStatus};
use soroban_sdk::{testutils::Address as _, testutils::Ledger, Address, Env};

fn setup() -> (Env, SubscriptionVaultClient<'static>, Address, Address, Address, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(SubscriptionVault, ());
    let client = SubscriptionVaultClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    
    let token = env.register_stellar_asset_contract_v2(admin.clone()).address();

    client.init(&token, &6, &admin, &100_000, &86400);

    let merchant = Address::generate(&env);
    let subscriber1 = Address::generate(&env);
    let subscriber2 = Address::generate(&env);

    let token_client = soroban_sdk::token::StellarAssetClient::new(&env, &token);
    token_client.mint(&subscriber1, &1000_000_000);
    token_client.mint(&subscriber2, &1000_000_000);

    (env, client, admin, token, merchant, subscriber1, subscriber2)
}

#[test]
fn test_happy_path_transfer() {
    let (env, client, _admin, token, merchant, sub1, sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    client.deposit_funds(&sub_id, &50_000, &None);

    let expires_at = env.ledger().timestamp() + 3600;
    client.initiate_transfer(&sub_id, &sub1, &sub2, &expires_at);

    client.accept_transfer(&sub_id, &sub2);

    let sub = client.get_subscription(&sub_id);
    assert_eq!(sub.subscriber, sub2);
    assert_eq!(sub.prepaid_balance, 50_000);
}

#[test]
fn test_active_transfer_respects_new_subscriber_cap_and_moves_count() {
    let (env, client, admin, token, merchant, sub1, sub2) = setup();
    let incoming_id = client.create_subscription_with_token(
        &sub1, &merchant, &token, &10_000, &86400, &false, &None, &None,
    );
    let existing_id = client.create_subscription_with_token(
        &sub2, &merchant, &token, &10_000, &86400, &false, &None, &None,
    );
    client.set_subscriber_active_cap(&admin, &sub2, &Some(1u32));

    assert_eq!(client.get_subscriber_active_count(&sub1), 1);
    assert_eq!(client.get_subscriber_active_count(&sub2), 1);

    let expires_at = env.ledger().timestamp() + 3600;
    client.initiate_transfer(&incoming_id, &sub1, &sub2, &expires_at);
    let rejected = client.try_accept_transfer(&incoming_id, &sub2);
    assert_eq!(
        rejected,
        Err(Ok(Error::MaxConcurrentSubscriptionsReached))
    );
    assert_eq!(client.get_subscription(&incoming_id).subscriber, sub1);
    assert_eq!(client.get_subscriber_active_count(&sub1), 1);
    assert_eq!(client.get_subscriber_active_count(&sub2), 1);

    client.set_subscriber_active_cap(&admin, &sub2, &Some(2u32));
    client.accept_transfer(&incoming_id, &sub2);
    assert_eq!(client.get_subscriber_active_count(&sub1), 0);
    assert_eq!(client.get_subscriber_active_count(&sub2), 2);
    assert_eq!(client.get_subscription(&existing_id).subscriber, sub2);
}

#[test]
fn test_transfer_rechecks_new_subscriber_credit_limit() {
    let (env, client, admin, token, merchant, sub1, sub2) = setup();
    let incoming_id = client.create_subscription_with_token(
        &sub1, &merchant, &token, &10_000, &86400, &false, &None, &None,
    );
    client.deposit_funds(&incoming_id, &50_000, &None);
    client.create_subscription_with_token(
        &sub2, &merchant, &token, &10_000, &86400, &false, &None, &None,
    );
    client.set_subscriber_credit_limit(&admin, &merchant, &sub2, &token, &15_000, &None::<u64>);

    let expires_at = env.ledger().timestamp() + 3600;
    client.initiate_transfer(&incoming_id, &sub1, &sub2, &expires_at);
    let rejected = client.try_accept_transfer(&incoming_id, &sub2);
    assert_eq!(rejected, Err(Ok(Error::CreditLimitExceeded)));
    assert_eq!(client.get_subscription(&incoming_id).subscriber, sub1);

    client.set_subscriber_credit_limit(&admin, &merchant, &sub2, &token, &100_000, &None::<u64>);
    client.accept_transfer(&incoming_id, &sub2);
    assert_eq!(client.get_subscription(&incoming_id).subscriber, sub2);
}

#[test]
fn test_merchant_veto_before_acceptance() {
    let (env, client, _admin, token, merchant, sub1, sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    let expires_at = env.ledger().timestamp() + 3600;
    client.initiate_transfer(&sub_id, &sub1, &sub2, &expires_at);

    // Merchant vetoes
    client.veto_transfer(&sub_id, &merchant);

    // Accept fails because intent is gone
    let res = client.try_accept_transfer(&sub_id, &sub2);
    assert_eq!(res.unwrap_err().unwrap().to_code(), Error::TransferIntentNotFound.to_code());
}

#[test]
fn test_merchant_veto_after_acceptance() {
    let (env, client, _admin, token, merchant, sub1, sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    let expires_at = env.ledger().timestamp() + 3600;
    client.initiate_transfer(&sub_id, &sub1, &sub2, &expires_at);

    client.accept_transfer(&sub_id, &sub2);

    // Merchant tries to veto after acceptance
    let res = client.try_veto_transfer(&sub_id, &merchant);
    assert_eq!(res.unwrap_err().unwrap().to_code(), Error::TransferIntentNotFound.to_code());
}

#[test]
fn test_expired_intent() {
    let (env, client, _admin, token, merchant, sub1, sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    let expires_at = env.ledger().timestamp() + 3600;
    client.initiate_transfer(&sub_id, &sub1, &sub2, &expires_at);

    // Time passes past expiry
    env.ledger().set_timestamp(expires_at + 1);

    // Accept fails due to expiry
    let res = client.try_accept_transfer(&sub_id, &sub2);
    assert_eq!(res.unwrap_err().unwrap().to_code(), Error::TransferIntentExpired.to_code());
}

#[test]
fn test_transfer_to_self() {
    let (env, client, _admin, token, merchant, sub1, _sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    let expires_at = env.ledger().timestamp() + 3600;
    let res = client.try_initiate_transfer(&sub_id, &sub1, &sub1, &expires_at);
    assert_eq!(res.unwrap_err().unwrap().to_code(), Error::InvalidTransferTarget.to_code());
}

#[test]
fn test_transfer_to_blocklisted_subscriber_is_rejected() {
    let (env, client, admin, token, merchant, sub1, sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    client.add_to_blocklist(
        &admin,
        &sub2,
        &Some(soroban_sdk::String::from_str(&env, "blocked transfer target")),
    );

    let expires_at = env.ledger().timestamp() + 3600;
    client.initiate_transfer(&sub_id, &sub1, &sub2, &expires_at);

    assert_eq!(
        client.try_accept_transfer(&sub_id, &sub2),
        Err(Ok(Error::SubscriberBlocklisted))
    );
    assert_eq!(client.get_subscription(&sub_id).subscriber, sub1);
}

#[test]
fn test_transfer_subscription_happy_path() {
    let (env, client, _admin, token, merchant, sub1, sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );
    client.deposit_funds(&sub_id, &50_000, &None);

    assert_eq!(client.get_subscriber_active_count(&sub1), 1);
    assert_eq!(client.get_subscriber_active_count(&sub2), 0);

    client.transfer_subscription(&sub_id, &sub1, &sub2);

    let sub = client.get_subscription(&sub_id);
    assert_eq!(sub.subscriber, sub2);
    assert_eq!(sub.prepaid_balance, 50_000);
    assert_eq!(client.get_subscriber_active_count(&sub1), 0);
    assert_eq!(client.get_subscriber_active_count(&sub2), 1);
}

#[test]
fn test_transfer_subscription_requires_both_auths() {
    let (env, client, _admin, token, merchant, sub1, sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    // Only the current subscriber authorizes; new_subscriber auth is missing.
    env.mock_auths(&[soroban_sdk::testutils::MockAuth {
        address: &sub1,
        invoke: &soroban_sdk::testutils::MockAuthInvoke {
            contract: &client.address,
            fn_name: "transfer_subscription",
            args: (&sub_id, &sub1, &sub2).into_val(&env),
            sub_invokes: &[],
        },
    }]);
    let res = client.try_transfer_subscription(&sub_id, &sub1, &sub2);
    assert!(res.is_err());
    assert_eq!(client.get_subscription(&sub_id).subscriber, sub1);

    // Only the new subscriber authorizes; current subscriber auth is missing.
    env.mock_auths(&[soroban_sdk::testutils::MockAuth {
        address: &sub2,
        invoke: &soroban_sdk::testutils::MockAuthInvoke {
            contract: &client.address,
            fn_name: "transfer_subscription",
            args: (&sub_id, &sub1, &sub2).into_val(&env),
            sub_invokes: &[],
        },
    }]);
    let res = client.try_transfer_subscription(&sub_id, &sub1, &sub2);
    assert!(res.is_err());
    assert_eq!(client.get_subscription(&sub_id).subscriber, sub1);
}

#[test]
fn test_transfer_subscription_rejects_self_transfer() {
    let (env, client, _admin, token, merchant, sub1, _sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    let res = client.try_transfer_subscription(&sub_id, &sub1, &sub1);
    assert_eq!(res.unwrap_err().unwrap().to_code(), Error::InvalidTransferTarget.to_code());
}

#[test]
fn test_transfer_subscription_rejects_cancelled_and_expired() {
    let (env, client, _admin, token, merchant, sub1, sub2) = setup();

    // Cancelled subscription
    let cancelled_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );
    client.cancel_subscription(&cancelled_id, &sub1);
    let res = client.try_transfer_subscription(&cancelled_id, &sub1, &sub2);
    assert!(res.is_err());
    assert_eq!(client.get_subscription(&cancelled_id).subscriber, sub1);

    // Expired subscription
    let expired_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );
    env.ledger().set_timestamp(env.ledger().timestamp() + 86400 * 2);
    let res = client.try_transfer_subscription(&expired_id, &sub1, &sub2);
    assert!(res.is_err());
    assert_eq!(client.get_subscription(&expired_id).subscriber, sub1);
}

#[test]
fn test_get_total_charged_accumulates_and_ignores_failures() {
    let (env, client, _admin, token, merchant, sub1, _sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    assert_eq!(client.get_total_charged(&sub_id), 0);

    client.deposit_funds(&sub_id, &100_000, &None);
    client.charge_subscription(&sub_id);
    assert_eq!(client.get_total_charged(&sub_id), 10_000);

    env.ledger().set_timestamp(env.ledger().timestamp() + 86400);
    client.charge_subscription(&sub_id);
    assert_eq!(client.get_total_charged(&sub_id), 20_000);

    // A failed charge (insufficient balance) must not change the total.
    let poor_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );
    let res = client.try_charge_subscription(&poor_id);
    assert!(res.is_err());
    assert_eq!(client.get_total_charged(&poor_id), 0);
}

#[test]
fn test_set_interval_spending_cap_validation_and_auth() {
    let (env, client, _admin, token, merchant, sub1, _sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    // Non-positive caps are rejected.
    assert!(client.try_set_interval_spending_cap(&sub_id, &sub1, &0).is_err());
    assert!(client.try_set_interval_spending_cap(&sub_id, &sub1, &-1).is_err());

    // Requires subscriber auth.
    env.mock_auths(&[]);
    assert!(client.try_set_interval_spending_cap(&sub_id, &sub1, &5_000).is_err());

    env.mock_all_auths();
    client.set_interval_spending_cap(&sub_id, &sub1, &5_000);
}

#[test]
fn test_interval_spending_cap_enforced_and_resets_on_rollover() {
    let (env, client, _admin, token, merchant, sub1, _sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );
    client.deposit_funds(&sub_id, &100_000, &None);
    client.set_interval_spending_cap(&sub_id, &sub1, &15_000);

    // First charge within cap succeeds.
    client.charge_subscription(&sub_id);

    // Second charge in the same interval would exceed the 15_000 cap.
    env.ledger().set_timestamp(env.ledger().timestamp() + 86400);
    let res = client.try_charge_subscription(&sub_id);
    assert!(res.is_err());

    // After the interval rolls over, charging is allowed again.
    env.ledger().set_timestamp(env.ledger().timestamp() + 86400);
    client.charge_subscription(&sub_id);
}

#[test]
fn test_deposit_funds_event_includes_updated_prepaid_balance() {
    let (env, client, _admin, token, merchant, sub1, _sub2) = setup();

    let sub_id = client.create_subscription_with_token(
        &sub1,
        &merchant,
        &token,
        &10_000,
        &86400,
        &false,
        &None,
        &None,
    );

    client.deposit_funds(&sub_id, &25_000, &None);
    client.deposit_funds(&sub_id, &15_000, &None);

    let events = env.events().all();
    let mut found = false;
    for (contract, topics, data) in events.iter() {
        if contract != client.address {
            continue;
        }
        let _ = &topics;
        if let Ok(ev) = crate::types::FundsDepositedEvent::try_from_val(&env, &data) {
            if ev.subscription_id == sub_id && ev.amount == 15_000 {
                assert_eq!(ev.prepaid_balance, 40_000);
                found = true;
            }
        }
    }
    assert!(found, "FundsDeposited event with updated prepaid_balance not found");
}
