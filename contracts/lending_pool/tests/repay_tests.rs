mod common;

use soroban_sdk::{testutils::Address as TestAddress, Address, Env};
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
fn test_full_repayment_clears_debt() {
    let env = Env::default();
    let (lp, admin, asset, user) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&admin, &asset, &(10 * SCALE));
    lp.deposit(&user, &asset, &(10 * SCALE));
    lp.borrow(&user, &asset, &(3 * SCALE));

    lp.repay(&user, &asset, &(3 * SCALE));
    assert_eq!(lp.get_user_borrow(&user, &asset), 0);
}

#[test]
fn test_partial_repayment_reduces_debt() {
    let env = Env::default();
    let (lp, admin, asset, user) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&admin, &asset, &(10 * SCALE));
    lp.deposit(&user, &asset, &(10 * SCALE));
    lp.borrow(&user, &asset, &(3 * SCALE));

    lp.repay(&user, &asset, &(2 * SCALE));
    assert_eq!(lp.get_user_borrow(&user, &asset), SCALE);
}

#[test]
fn test_repay_more_than_debt_caps_at_debt() {
    let env = Env::default();
    let (lp, admin, asset, user) = setup(&env);
    env.mock_all_auths();

    let token = MockTokenClient::new(&env, &asset);

    lp.deposit(&admin, &asset, &(10 * SCALE));
    lp.deposit(&user, &asset, &(10 * SCALE));
    lp.borrow(&user, &asset, &(2 * SCALE));

    let balance_before = token.balance(&user);
    // Try to repay 5 tokens when only 2 are owed; should only pull 2 tokens.
    lp.repay(&user, &asset, &(5 * SCALE));
    let balance_after = token.balance(&user);

    assert_eq!(lp.get_user_borrow(&user, &asset), 0);
    assert_eq!(balance_before - balance_after, 2 * SCALE);
}
