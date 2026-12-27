mod common;

use interest_rate_model::{InterestRateModel, InterestRateModelClient};
use lending_pool::{LendingPool, LendingPoolClient};
use soroban_sdk::{testutils::Address as TestAddress, Address, Env};

use common::{deploy_market, MockOracle, MockOracleClient, MockTokenClient};

const SCALE: i128 = 1_000_000_000_000_000_000;

fn setup(
    env: &Env,
) -> (
    LendingPoolClient<'_>,
    MockOracleClient<'_>,
    Address,
    Address,
    Address,
) {
    let admin = Address::generate(env);
    let irm_id = env.register_contract(None, InterestRateModel);
    let irm = InterestRateModelClient::new(env, &irm_id);
    irm.initialize(&200, &1000, &30000, &8000);

    let oracle_id = env.register_contract(None, MockOracle);
    let oracle = MockOracleClient::new(env, &oracle_id);

    let lp = LendingPoolClient::new(env, &env.register_contract(None, LendingPool));
    lp.initialize(&admin, &oracle_id, &irm_id);

    let usdc = Address::generate(env);
    let usdc_ltoken = deploy_market(env, &lp.address, &usdc);
    oracle.set_price(&usdc, &SCALE);

    let xlm = Address::generate(env);
    let xlm_ltoken = deploy_market(env, &lp.address, &xlm);
    oracle.set_price(&xlm, &SCALE);

    env.mock_all_auths();
    lp.add_asset(&usdc, &usdc_ltoken, &8000, &8500, &500, &1000);
    lp.add_asset(&xlm, &xlm_ltoken, &7500, &8000, &500, &1000);

    (lp, oracle, admin, usdc, xlm)
}

#[test]
#[should_panic(expected = "exceeds supply cap")]
fn test_dynamic_liquidity_fed_cap_blocks_excess_deposit() {
    let env = Env::default();
    let (lp, oracle, _admin, usdc, _xlm) = setup(&env);
    let user = Address::generate(&env);
    env.mock_all_auths();

    MockTokenClient::new(&env, &usdc).mint(&user, &(200 * SCALE));

    // Market liquidity = $100, cap = 25% of liquidity -> effective cap = 25 USDC.
    oracle.set_asset_liquidity(&usdc, &(100 * SCALE));
    lp.set_pool_liquidity_cap_bps(&0, &usdc, &2500);
    assert_eq!(lp.get_effective_supply_cap(&0, &usdc), 25 * SCALE);

    // Depositing 30 USDC exceeds the dynamic 25 USDC cap.
    lp.deposit(&user, &usdc, &(30 * SCALE));
}

#[test]
fn test_dynamic_liquidity_fed_cap_tracks_liquidity_growth() {
    let env = Env::default();
    let (lp, oracle, _admin, usdc, _xlm) = setup(&env);
    let user = Address::generate(&env);
    env.mock_all_auths();

    MockTokenClient::new(&env, &usdc).mint(&user, &(200 * SCALE));

    oracle.set_asset_liquidity(&usdc, &(100 * SCALE));
    lp.set_pool_liquidity_cap_bps(&0, &usdc, &2500);
    assert_eq!(lp.get_effective_supply_cap(&0, &usdc), 25 * SCALE);

    // Liquidity doubles to $200 -> cap automatically rises to 50 USDC.
    oracle.set_asset_liquidity(&usdc, &(200 * SCALE));
    assert_eq!(lp.get_effective_supply_cap(&0, &usdc), 50 * SCALE);
    lp.deposit(&user, &usdc, &(50 * SCALE));
}

#[test]
fn test_backstop_deposit_and_withdraw_roundtrip() {
    let env = Env::default();
    let (lp, _oracle, _admin, usdc, _xlm) = setup(&env);
    let staker = Address::generate(&env);
    env.mock_all_auths();

    let token = MockTokenClient::new(&env, &usdc);
    token.mint(&staker, &(100 * SCALE));

    let shares = lp.deposit_backstop(&0, &staker, &usdc, &(40 * SCALE));
    assert_eq!(shares, 40 * SCALE);
    assert_eq!(lp.get_backstop_balance(&0, &usdc), 40 * SCALE);
    assert_eq!(lp.get_user_backstop_shares(&0, &staker, &usdc), 40 * SCALE);

    let withdrawn = lp.withdraw_backstop(&0, &staker, &usdc, &(40 * SCALE));
    assert_eq!(withdrawn, 40 * SCALE);
    assert_eq!(lp.get_backstop_balance(&0, &usdc), 0);
    assert_eq!(token.balance(&staker), 100 * SCALE);
}

#[test]
fn test_bad_debt_waterfall_reserve_backstop_and_residual() {
    let env = Env::default();
    let (lp, _oracle, _admin, usdc, _xlm) = setup(&env);
    let supplier = Address::generate(&env);
    let staker = Address::generate(&env);
    let borrower = Address::generate(&env);
    env.mock_all_auths();

    let token = MockTokenClient::new(&env, &usdc);
    token.mint(&supplier, &(100 * SCALE));
    token.mint(&staker, &(100 * SCALE));

    lp.deposit(&supplier, &usdc, &(100 * SCALE));
    // Backstop stake = 15 USDC.
    lp.deposit_backstop(&0, &staker, &usdc, &(15 * SCALE));

    // Simulate an uncollateralized underwater borrower holding 30 USDC debt
    // and 5 USDC accrued protocol reserve in pool storage.
    env.as_contract(&lp.address, || {
        let mut state = lending_pool::storage::read_pool_asset_state(&env, 0, &usdc).unwrap();
        state.total_borrows += 30 * SCALE;
        lending_pool::storage::write_pool_asset_state(&env, 0, &usdc, &state);
        lending_pool::storage::set_pool_user_borrow(&env, 0, &borrower, &usdc, 30 * SCALE);
        lending_pool::storage::write_pool_reserve(&env, 0, &usdc, 5 * SCALE);
    });

    // Waterfall: 5 reserve + 15 backstop + 10 residual bad debt = 30 USDC.
    let (from_reserve, from_backstop, residual) =
        lp.cover_bad_debt(&0, &borrower, &usdc, &(30 * SCALE));
    assert_eq!(from_reserve, 5 * SCALE);
    assert_eq!(from_backstop, 15 * SCALE);
    assert_eq!(residual, 10 * SCALE);

    assert_eq!(lp.get_pool_reserve(&0, &usdc), 0);
    assert_eq!(lp.get_backstop_balance(&0, &usdc), 0);
    assert_eq!(lp.get_pool_bad_debt(&0, &usdc), 10 * SCALE);
    assert_eq!(lp.get_user_borrow(&borrower, &usdc), 0);

    // Backstop staker's shares are now worth 0 due to full drawdown.
    let redeemed = lp.withdraw_backstop(&0, &staker, &usdc, &(15 * SCALE));
    assert_eq!(redeemed, 0);
}

#[test]
#[should_panic(expected = "still has collateral")]
fn test_cover_bad_debt_panics_when_borrower_has_collateral() {
    let env = Env::default();
    let (lp, _oracle, _admin, usdc, xlm) = setup(&env);
    let supplier = Address::generate(&env);
    let borrower = Address::generate(&env);
    env.mock_all_auths();

    MockTokenClient::new(&env, &usdc).mint(&supplier, &(100 * SCALE));
    MockTokenClient::new(&env, &xlm).mint(&borrower, &(100 * SCALE));
    lp.deposit(&supplier, &usdc, &(100 * SCALE));
    lp.deposit(&borrower, &xlm, &(20 * SCALE));
    lp.borrow(&borrower, &usdc, &(10 * SCALE));

    let _ = lp.cover_bad_debt(&0, &borrower, &usdc, &(10 * SCALE));
}
