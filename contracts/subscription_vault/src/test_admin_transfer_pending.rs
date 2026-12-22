use crate::{ProposalKind, SubscriptionVault, SubscriptionVaultClient};
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    Address, Env,
};

fn setup<'a>(env: &'a Env) -> (SubscriptionVaultClient<'a>, Address) {
    env.mock_all_auths();
    let admin = Address::generate(env);
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(env))
        .address();
    let contract_id = env.register(SubscriptionVault, ());
    let client = SubscriptionVaultClient::new(env, &contract_id);
    client.init(&token, &6, &admin, &1_000_000i128, &86_400);
    (client, admin)
}

#[test]
fn rotate_admin_keeps_current_admin_until_new_admin_accepts() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);

    client.rotate_admin(&admin, &new_admin, &0);

    assert_eq!(client.get_admin(), admin);
    assert_eq!(client.get_admin_proposal().unwrap().new_admin, new_admin);
    client.set_min_topup(&admin, &2_000_000i128);
    assert!(client
        .try_set_min_topup(&new_admin, &3_000_000i128)
        .is_err());
    let impostor = Address::generate(&env);
    assert!(client.try_claim_admin_role(&impostor).is_err());
    assert_eq!(client.get_admin(), admin);

    client.claim_admin_role(&new_admin);
    assert_eq!(client.get_admin(), new_admin);
    assert!(client.try_set_min_topup(&admin, &4_000_000i128).is_err());
}

#[test]
fn governance_rotation_also_requires_new_admin_acceptance() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);
    client.add_guardian(&admin, &admin, &100);

    let eta = env.ledger().timestamp() + 100;
    let proposal_id = client.submit_proposal(
        &ProposalKind::RotateAdmin,
        &new_admin,
        &None,
        &0,
        &5_000,
        &eta,
    );
    client.vote_proposal(&proposal_id, &true);
    env.ledger().set_timestamp(eta);
    client.execute_proposal(&proposal_id);

    assert_eq!(client.get_admin(), admin);
    assert_eq!(client.get_admin_proposal().unwrap().new_admin, new_admin);

    client.claim_admin_role(&new_admin);
    assert_eq!(client.get_admin(), new_admin);
}
