mod common;

use soroban_sdk::{testutils::{Address as TestAddress, Ledger}, Address, Env};
use lending_pool::{LendingPool, LendingPoolClient};
use interest_rate_model::{InterestRateModel, InterestRateModelClient};

use common::{deploy_market, MockOracle, MockTokenClient};

const SCALE: i128 = 1_000_000_000_000_000_000;

/// Shared setup: registers the IRM, LendingPool, MockOracle, a MockToken
/// (as the underlying asset), and a real LToken.
/// Returns `(lp, admin, asset, user)`.
fn setup(env: &Env) -> (LendingPoolClient<'_>, Address, Address, Address) {
    let admin = Address::generate(env);
    let user = Address::generate(env);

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
    token.mint(&admin, &(100 * SCALE));
    token.mint(&user, &(100 * SCALE));
    lp.add_asset(&asset, &ltoken_id, &7500, &8000, &500, &1000);

    (lp, admin, asset, user)
}

#[test]
fn test_borrow_within_ltv_succeeds() {
    let env = Env::default();
    let (lp, _admin, asset, user) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&user, &asset, &(10 * SCALE));
    // LTV is 75%, so borrowing 7 tokens against 10 deposited is valid.
    lp.borrow(&user, &asset, &(7 * SCALE));

    let hf = lp.get_health_factor(&user);
    assert!(hf >= SCALE, "Health factor should be >= 1.0");
    assert_eq!(lp.get_user_borrow(&user, &asset), 7 * SCALE);
}

#[test]
#[should_panic(expected = "LTV")]
fn test_borrow_exceeds_ltv_fails() {
    let env = Env::default();
    let (lp, admin, asset, user) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&admin, &asset, &(20 * SCALE));
    lp.deposit(&user, &asset, &(10 * SCALE));
    // LTV is 75% (max 7.5 tokens); borrowing 8 tokens must fail.
    lp.borrow(&user, &asset, &(8 * SCALE));
}

#[test]
#[should_panic(expected = "LTV")]
fn test_borrow_without_collateral_fails() {
    let env = Env::default();
    let (lp, admin, asset, user) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&admin, &asset, &(10 * SCALE));
    lp.borrow(&user, &asset, &(5 * SCALE));
}

#[test]
#[should_panic(expected = "insufficient liquidity")]
fn test_borrow_insufficient_liquidity_fails() {
    let env = Env::default();
    let (lp, _admin, asset, user) = setup(&env);
    env.mock_all_auths();

    lp.borrow(&user, &asset, &SCALE);
}

#[test]
fn test_borrow_updates_debt_and_accrues_interest() {
    let env = Env::default();
    let (lp, admin, asset, user) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&admin, &asset, &(10 * SCALE));
    lp.deposit(&user, &asset, &(10 * SCALE));
    lp.borrow(&user, &asset, &(5 * SCALE));

    assert_eq!(lp.get_user_borrow(&user, &asset), 5 * SCALE);

    // Advance ledger by 1 year; debt should increase due to accrued interest.
    env.ledger().set_timestamp(31_536_000);
    // Trigger accrual via a small deposit.
    lp.deposit(&admin, &asset, &SCALE);

    let debt_after_year = lp.get_user_borrow(&user, &asset);
    assert!(
        debt_after_year > 5 * SCALE,
        "Debt should accrue interest over time"
    );
}
