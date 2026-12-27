mod common;

use soroban_sdk::{testutils::Address as TestAddress, Address, Env};
use lending_pool::{LendingPool, LendingPoolClient};
use interest_rate_model::{InterestRateModel, InterestRateModelClient};

use common::{deploy_market, MockOracle, MockTokenClient};

const SCALE: i128 = 1_000_000_000_000_000_000;

fn setup(env: &Env) -> (LendingPoolClient<'_>, Address, Address, Address, Address) {
    let admin = Address::generate(env);
    let user = Address::generate(env);
    let supplier = Address::generate(env);

    let irm_id = env.register_contract(None, InterestRateModel);
    let irm = InterestRateModelClient::new(env, &irm_id);
    irm.initialize(&200, &1000, &30000, &8000);

    let oracle_id = env.register_contract(None, MockOracle);
    let lp = LendingPoolClient::new(env, &env.register_contract(None, LendingPool));
    lp.initialize(&admin, &oracle_id, &irm_id);

    let asset = Address::generate(env);
    let ltoken_0 = deploy_market(env, &lp.address, &asset);
    let token = MockTokenClient::new(env, &asset);

    env.mock_all_auths();
    token.mint(&supplier, &(100 * SCALE));
    token.mint(&user, &(100 * SCALE));
    lp.add_asset(&asset, &ltoken_0, &7500, &8000, &500, &1000);

    (lp, admin, asset, user, supplier)
}

#[test]
#[should_panic(expected = "LTV")]
fn test_isolated_pools_do_not_share_collateral() {
    let env = Env::default();
    let (lp, _admin, asset, user, supplier) = setup(&env);
    env.mock_all_auths();

    // Create a second permissionless isolated pool (pool_id = 1) with its own LToken.
    let pool_1 = lp.create_pool(&false);
    assert_eq!(pool_1, 1);

    let ltoken_1 = env.register_contract(None, ltoken::LToken);
    let ltoken_1_client = ltoken::LTokenClient::new(&env, &ltoken_1);
    ltoken_1_client.initialize(
        &lp.address,
        &asset,
        &soroban_sdk::String::from_str(&env, "Lumen RWA XLM"),
        &soroban_sdk::String::from_str(&env, "lrXLM"),
    );
    lp.add_pool_asset(&pool_1, &asset, &ltoken_1, &7500, &8000, &500, &1000);

    // Supplier provides liquidity in pool 1.
    lp.deposit_in_pool(&pool_1, &supplier, &asset, &(50 * SCALE));

    // User deposits collateral ONLY in pool 0.
    lp.deposit(&user, &asset, &(20 * SCALE));

    // Borrowing in pool 1 must fail because pool 0 collateral is isolated.
    lp.borrow_in_pool(&pool_1, &user, &asset, &(5 * SCALE));
}

#[test]
#[should_panic(expected = "not allowlisted")]
fn test_permissioned_pool_rejects_non_member() {
    let env = Env::default();
    let (lp, _admin, asset, user, _supplier) = setup(&env);
    env.mock_all_auths();

    let rwa_pool = lp.create_pool(&true);
    let ltoken_rwa = env.register_contract(None, ltoken::LToken);
    let ltoken_rwa_client = ltoken::LTokenClient::new(&env, &ltoken_rwa);
    ltoken_rwa_client.initialize(
        &lp.address,
        &asset,
        &soroban_sdk::String::from_str(&env, "Lumen Inst XLM"),
        &soroban_sdk::String::from_str(&env, "liXLM"),
    );
    lp.add_pool_asset(&rwa_pool, &asset, &ltoken_rwa, &7500, &8000, &500, &1000);

    // Un-allowlisted user cannot deposit into permissioned pool.
    lp.deposit_in_pool(&rwa_pool, &user, &asset, &(10 * SCALE));
}

#[test]
fn test_permissioned_pool_allows_allowlisted_member_full_flow() {
    let env = Env::default();
    let (lp, _admin, asset, user, supplier) = setup(&env);
    env.mock_all_auths();

    let rwa_pool = lp.create_pool(&true);
    let ltoken_rwa = env.register_contract(None, ltoken::LToken);
    let ltoken_rwa_client = ltoken::LTokenClient::new(&env, &ltoken_rwa);
    ltoken_rwa_client.initialize(
        &lp.address,
        &asset,
        &soroban_sdk::String::from_str(&env, "Lumen Inst XLM"),
        &soroban_sdk::String::from_str(&env, "liXLM"),
    );
    lp.add_pool_asset(&rwa_pool, &asset, &ltoken_rwa, &7500, &8000, &500, &1000);

    lp.set_pool_member(&rwa_pool, &supplier, &true);
    lp.set_pool_member(&rwa_pool, &user, &true);
    assert!(lp.is_pool_member(&rwa_pool, &user));

    lp.deposit_in_pool(&rwa_pool, &supplier, &asset, &(30 * SCALE));
    lp.deposit_in_pool(&rwa_pool, &user, &asset, &(20 * SCALE));
    lp.borrow_in_pool(&rwa_pool, &user, &asset, &(10 * SCALE));

    assert!(lp.get_pool_health_factor(&rwa_pool, &user) >= SCALE);

    lp.repay_in_pool(&rwa_pool, &user, &asset, &(10 * SCALE));
    lp.withdraw_in_pool(&rwa_pool, &user, &asset, &(20 * SCALE));
}

#[test]
#[should_panic(expected = "exceeds supply cap")]
fn test_supply_cap_enforced() {
    let env = Env::default();
    let (lp, _admin, asset, user, _supplier) = setup(&env);
    env.mock_all_auths();

    lp.set_pool_asset_caps(&0, &asset, &(15 * SCALE), &0);
    lp.deposit(&user, &asset, &(20 * SCALE));
}

#[test]
#[should_panic(expected = "exceeds borrow cap")]
fn test_borrow_cap_enforced() {
    let env = Env::default();
    let (lp, _admin, asset, user, supplier) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&supplier, &asset, &(50 * SCALE));
    lp.deposit(&user, &asset, &(20 * SCALE));
    lp.set_pool_asset_caps(&0, &asset, &0, &(5 * SCALE));
    lp.borrow(&user, &asset, &(10 * SCALE));
}

#[test]
#[should_panic(expected = "pool is frozen")]
fn test_frozen_pool_blocks_deposits() {
    let env = Env::default();
    let (lp, _admin, asset, user, _supplier) = setup(&env);
    env.mock_all_auths();

    lp.set_pool_frozen(&0, &true);
    lp.deposit(&user, &asset, &(10 * SCALE));
}

#[test]
fn test_fx_volatility_haircut_reduces_health_factor() {
    let env = Env::default();
    let (lp, _admin, asset, user, supplier) = setup(&env);
    env.mock_all_auths();

    lp.deposit(&supplier, &asset, &(50 * SCALE));
    lp.deposit(&user, &asset, &(20 * SCALE));
    lp.borrow(&user, &asset, &(10 * SCALE));

    let hf_before = lp.get_health_factor(&user);

    // Apply a 10% (1000 bps) FX volatility haircut for BRLT/EURC-style exposure.
    let anchor = Address::generate(&env);
    lp.set_pool_fx_risk_config(
        &0,
        &asset,
        &lending_pool::storage::FxRiskConfig {
            issuer_anchor: anchor,
            currency_code: soroban_sdk::Symbol::new(&env, "BRLT"),
            fx_volatility_haircut_bps: 1000,
            settlement_window_secs: 3600,
        },
    );

    let hf_after = lp.get_health_factor(&user);
    assert!(hf_after < hf_before);
}
