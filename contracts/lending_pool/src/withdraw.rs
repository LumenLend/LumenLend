use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest_in_pool, from_scaled, to_scaled},
    external::LTokenClient,
    health,
    math::{mul_div, SCALE},
    storage,
    token::TokenClient,
};

/// Withdraw deposited collateral (up to available liquidity) from `pool_id`.
pub fn withdraw_in_pool(
    env: Env,
    pool_id: u32,
    withdrawer: Address,
    asset: Address,
    amount: i128,
) {
    withdrawer.require_auth();
    storage::require_pool_access(&env, pool_id, &withdrawer);

    if amount <= 0 {
        panic!("withdraw: amount must be positive");
    }

    accrue_interest_in_pool(&env, pool_id, &asset);

    let config =
        storage::read_pool_asset_config(&env, pool_id, &asset).expect("Asset not registered");
    let mut state = storage::read_pool_asset_state(&env, pool_id, &asset)
        .expect("Asset state not initialized");

    let user_scaled_deposit = storage::get_pool_user_deposit(&env, pool_id, &withdrawer, &asset);
    let user_actual_deposit = from_scaled(user_scaled_deposit, state.deposit_index);
    if user_actual_deposit < amount {
        panic!("withdraw: insufficient deposit balance");
    }

    let total_liquidity = state.total_deposits - state.total_borrows;
    if total_liquidity < amount {
        panic!("withdraw: insufficient liquidity");
    }

    if amount == user_actual_deposit {
        storage::set_pool_user_deposit(&env, pool_id, &withdrawer, &asset, 0);
    } else {
        let scaled_withdraw = to_scaled(amount, state.deposit_index);
        storage::set_pool_user_deposit(
            &env,
            pool_id,
            &withdrawer,
            &asset,
            user_scaled_deposit.saturating_sub(scaled_withdraw),
        );
    }

    state.total_deposits = state.total_deposits.saturating_sub(amount);
    storage::write_pool_asset_state(&env, pool_id, &asset, &state);

    let hf_after = health::get_pool_health_factor(&env, pool_id, &withdrawer);
    if hf_after < SCALE {
        panic!("withdraw: health factor would drop below 1.0");
    }

    let ltoken_client = LTokenClient::new(&env, &config.ltoken_address);
    let exchange_rate = ltoken_client.exchange_rate();
    let ltoken_amount = mul_div(amount, SCALE, exchange_rate);
    ltoken_client.burn(&withdrawer, &ltoken_amount);

    let token_client = TokenClient::new(&env, &asset);
    token_client.transfer(&env.current_contract_address(), &withdrawer, &amount);

    env.events().publish(
        (Symbol::new(&env, "withdraw"), pool_id, withdrawer, asset),
        amount,
    );
}
