use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest, from_scaled, to_scaled},
    external::LTokenClient,
    health,
    math::{mul_div, SCALE},
    storage,
    token::TokenClient,
};

/// Withdraw deposited collateral (up to available liquidity).
///
/// 1. Accrue interest first
/// 2. Check user has sufficient deposit balance
/// 3. Check protocol has sufficient liquidity
/// 4. Update state and verify resulting health factor remains >= 1e18
/// 5. Burn lTokens from withdrawer
/// 6. Transfer underlying asset to withdrawer
/// 7. Emit event
pub fn withdraw(env: Env, withdrawer: Address, asset: Address, amount: i128) {
    withdrawer.require_auth();

    if amount <= 0 {
        panic!("withdraw: amount must be positive");
    }

    accrue_interest(&env, &asset);

    let config = storage::read_asset_config(&env, &asset).expect("Asset not registered");
    let mut state = storage::read_asset_state(&env, &asset).expect("Asset state not initialized");

    let user_scaled_deposit = storage::get_user_deposit(&env, &withdrawer, &asset);
    let user_actual_deposit = from_scaled(user_scaled_deposit, state.deposit_index);
    if user_actual_deposit < amount {
        panic!("withdraw: insufficient deposit balance");
    }

    let total_liquidity = state.total_deposits - state.total_borrows;
    if total_liquidity < amount {
        panic!("withdraw: insufficient liquidity");
    }

    // Update balances before checking post-withdrawal solvency.
    if amount == user_actual_deposit {
        storage::set_user_deposit(&env, &withdrawer, &asset, 0);
    } else {
        let scaled_withdraw = to_scaled(amount, state.deposit_index);
        storage::set_user_deposit(
            &env,
            &withdrawer,
            &asset,
            user_scaled_deposit.saturating_sub(scaled_withdraw),
        );
    }

    state.total_deposits = state.total_deposits.saturating_sub(amount);
    storage::write_asset_state(&env, &asset, &state);

    let hf_after = health::get_health_factor(&env, &withdrawer);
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
        (Symbol::new(&env, "withdraw"), withdrawer, asset),
        amount,
    );
}
