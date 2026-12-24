mod common;

use soroban_sdk::{
    testutils::{Address as TestAddress, Ledger},
    Address, Env,
};
use lending_pool::{LendingPool, LendingPoolClient};
use interest_rate_model::{InterestRateModel, InterestRateModelClient};

use common::{deploy_market, MockOracle, MockTokenClient};

const SCALE: i128 = 1_000_000_000_000_000_000;

fn setup(env: &Env) -> (LendingPoolClient<'_>, Address, Address, Address, Address) {
    let admin = Address::generate(env);
    let alice = Address::generate(env);
    let bob = Address::generate(env);

    let irm_id = env.register_contract(None, InterestRateModel);
    let irm = InterestRateModelClient::new(env, &irm_id);
    irm.initialize(&200, &1000, &30000, &8000);

    let oracle_id = env.register_contract(None, MockOracle);
    let lp = LendingPoolClient::new(env, &env.register_contract(None, LendingPool));
    lp.initialize(&admin, &oracle_id, &irm_id);

    let asset = Address::generate(env);
    let ltoken_id = deploy_market(env, &lp.address, &asset);
    let token = MockTokenClient::new(env, &asset);

    env.mock_all_auths();
    token.mint(&alice, &(1000 * SCALE));
    token.mint(&bob, &(1000 * SCALE));
    lp.add_asset(&asset, &ltoken_id, &7500, &8000, &500, &1000);

    (lp, admin, asset, alice, bob)
}

#[test]
fn test_two_step_admin_transfer_succeeds() {
    let env = Env::default();
    let (lp, _admin, _asset, alice, _bob) = setup(&env);
    env.mock_all_auths();

    lp.propose_admin(&alice);
    lp.accept_admin();

    // New admin (alice) can create an isolated pool.
    let pool_id = lp.create_pool(&false);
    assert_eq!(pool_id, 1);
}

#[test]
#[should_panic(expected = "timelock not elapsed")]
fn test_oracle_update_before_timelock_panics() {
    let env = Env::default();
    let (lp, _admin, _asset, _alice, _bob) = setup(&env);
    env.mock_all_auths();

    let new_oracle = env.register_contract(None, MockOracle);
    lp.propose_oracle(&new_oracle);
    // Attempting immediate execution must fail.
    lp.execute_oracle_update();
}

#[test]
fn test_oracle_update_after_timelock_succeeds() {
    let env = Env::default();
    let (lp, _admin, _asset, _alice, _bob) = setup(&env);
    env.mock_all_auths();

    let new_oracle = env.register_contract(None, MockOracle);
    lp.propose_oracle(&new_oracle);

    env.ledger().set_timestamp(env.ledger().timestamp() + 86_400);
    lp.execute_oracle_update();

    let stored_oracle = env.as_contract(&lp.address, || {
        lending_pool::storage::read_oracle(&env).unwrap()
    });
    assert_eq!(stored_oracle, new_oracle);
}

#[test]
fn test_solvency_and_liquidity_invariants_across_operations() {
    let env = Env::default();
    let (lp, _admin, asset, alice, bob) = setup(&env);
    env.mock_all_auths();

    let token = MockTokenClient::new(&env, &asset);

    // 1. Alice supplies 200, Bob supplies 100.
    lp.deposit(&alice, &asset, &(200 * SCALE));
    lp.deposit(&bob, &asset, &(100 * SCALE));

    // 2. Bob borrows 60 (within 75% LTV of 100).
    lp.borrow(&bob, &asset, &(60 * SCALE));

    // 3. Advance time by 90 days and trigger accrual via Alice's deposit.
    env.ledger().set_timestamp(env.ledger().timestamp() + 90 * 86_400);
    lp.deposit(&alice, &asset, &(10 * SCALE));

    // 4. Bob repays 30 and Alice withdraws 50.
    lp.repay(&bob, &asset, &(30 * SCALE));
    lp.withdraw(&alice, &asset, &(50 * SCALE));

    // Verify invariants:
    // a) total_deposits >= total_borrows
    let (total_deposits, total_borrows) = lp.get_pool_asset_totals(&0, &asset);
    assert!(
        total_deposits >= total_borrows,
        "Pool solvency invariant violated"
    );

    // b) Pool's actual token balance covers net available liquidity (plus reserves).
    let pool_token_balance = token.balance(&lp.address);
    assert!(
        pool_token_balance >= total_deposits - total_borrows,
        "Token conservation invariant violated"
    );

    // c) Both users remain solvent.
    assert!(lp.get_health_factor(&alice) >= SCALE);
    assert!(lp.get_health_factor(&bob) >= SCALE);
}
