mod common;

use soroban_sdk::{testutils::Address as TestAddress, Address, Env};
use lending_pool::{LendingPool, LendingPoolClient};
use interest_rate_model::{InterestRateModel, InterestRateModelClient};

use common::{deploy_market, MockOracle, MockTokenClient};

const SCALE: i128 = 1_000_000_000_000_000_000;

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
    token.mint(&user, &(100 * SCALE));
    lp.add_asset(&asset, &ltoken_id, &7500, &8000, &500, &1000);

    (lp, admin, asset, user)
}

#[test]
fn test_withdraw_transfers_tokens_and_burns_ltokens() {
    let env = Env::default();
    let (lp, _admin, asset, user) = setup(&env);
    env.mock_all_auths();

    let token = MockTokenClient::new(&env, &asset);
    let initial_balance = token.balance(&user);

    lp.deposit(&user, &asset, &(10 * SCALE));
    assert_eq!(token.balance(&user), initial_balance - 10 * SCALE);

    lp.withdraw(&user, &asset, &(4 * SCALE));
    assert_eq!(token.balance(&user), initial_balance - 6 * SCALE);
    assert_eq!(lp.get_total_collateral_usd(&user), 6 * SCALE);
}

#[test]
#[should_panic(expected = "health factor would drop below 1.0")]
fn test_withdraw_prevented_when_it_breaks_health_factor() {
    let env = Env::default();
    let (lp, _admin, asset, user) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&user, &asset, &(10 * SCALE));
    lp.borrow(&user, &asset, &(7 * SCALE));

    // With 7 debt and 80% liquidation threshold, user needs at least 8.75 collateral.
    // Trying to withdraw 2 tokens (leaving 8) must fail.
    lp.withdraw(&user, &asset, &(2 * SCALE));
}
