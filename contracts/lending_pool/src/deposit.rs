use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest_in_pool, to_scaled},
    external::LTokenClient,
    health,
    math::{mul_div, SCALE},
    storage,
    token::TokenClient,
};

/// Compute the effective supply cap for `(pool_id, asset)`, taking the minimum
/// of the static `supply_cap` (if > 0) and the dynamic liquidity-fed cap
/// (`oracle.get_asset_liquidity(asset) * liquidity_cap_bps / 10_000 / price`)
/// when `liquidity_cap_bps > 0`. Returns `0` for unlimited.
pub fn get_effective_supply_cap(env: &Env, pool_id: u32, asset: &Address) -> i128 {
    let static_cap = storage::read_pool_asset_caps(env, pool_id, asset).supply_cap;
    let liq_cap_bps = storage::read_pool_liquidity_cap_bps(env, pool_id, asset);
    if liq_cap_bps == 0 {
        return static_cap;
    }

    let liq_usd = health::get_asset_liquidity(env, asset);
    let price = health::get_price(env, asset);
    if price <= 0 {
        panic!("deposit: invalid oracle price for liquidity cap");
    }
    let liq_cap_usd = mul_div(liq_usd, liq_cap_bps as i128, 10_000);
    let liq_cap_tokens = mul_div(liq_cap_usd, SCALE, price);

    if static_cap > 0 && static_cap < liq_cap_tokens {
        static_cap
    } else {
        liq_cap_tokens
    }
}

/// Deposit `amount` of `asset` into `pool_id` and mint lTokens to `depositor`.
pub fn deposit_in_pool(
    env: Env,
    pool_id: u32,
    depositor: Address,
    asset: Address,
    amount: i128,
) {
    depositor.require_auth();
    storage::require_pool_access(&env, pool_id, &depositor);

    if amount <= 0 {
        panic!("deposit: amount must be positive");
    }

    accrue_interest_in_pool(&env, pool_id, &asset);

    let config =
        storage::read_pool_asset_config(&env, pool_id, &asset).expect("Asset not registered");
    if !config.is_active {
        panic!("deposit: asset not active");
    }

    let mut state =
        storage::read_pool_asset_state(&env, pool_id, &asset).expect("Asset not registered");
    let liq_cap_bps = storage::read_pool_liquidity_cap_bps(&env, pool_id, &asset);
    let effective_cap = get_effective_supply_cap(&env, pool_id, &asset);
    if (effective_cap > 0 || liq_cap_bps > 0) && state.total_deposits + amount > effective_cap {
        panic!("deposit: exceeds supply cap");
    }

    let token_client = TokenClient::new(&env, &asset);
    token_client.transfer_from(
        &env.current_contract_address(),
        &depositor,
        &env.current_contract_address(),
        &amount,
    );

    let ltoken_client = LTokenClient::new(&env, &config.ltoken_address);
    let exchange_rate = ltoken_client.exchange_rate();
    let ltoken_amount = mul_div(amount, SCALE, exchange_rate);
    ltoken_client.mint(&depositor, &ltoken_amount);

    let scaled_deposit = to_scaled(amount, state.deposit_index);
    state.total_deposits += amount;
    storage::write_pool_asset_state(&env, pool_id, &asset, &state);

    let user_deposit = storage::get_pool_user_deposit(&env, pool_id, &depositor, &asset);
    storage::set_pool_user_deposit(
        &env,
        pool_id,
        &depositor,
        &asset,
        user_deposit + scaled_deposit,
    );

    env.events().publish(
        (Symbol::new(&env, "deposit"), pool_id, depositor, asset),
        amount,
    );
}
