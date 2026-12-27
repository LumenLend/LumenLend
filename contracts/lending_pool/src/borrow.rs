use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest_in_pool, to_scaled},
    health,
    math::SCALE,
    storage,
    token::TokenClient,
};

/// Borrow an asset against existing collateral within `pool_id`.
pub fn borrow_in_pool(
    env: Env,
    pool_id: u32,
    borrower: Address,
    asset: Address,
    amount: i128,
) {
    borrower.require_auth();
    storage::require_pool_access(&env, pool_id, &borrower);

    if amount <= 0 {
        panic!("borrow: amount must be positive");
    }

    accrue_interest_in_pool(&env, pool_id, &asset);

    let config =
        storage::read_pool_asset_config(&env, pool_id, &asset).expect("Asset not registered");
    if !config.is_active {
        panic!("borrow: asset not active");
    }

    let mut state = storage::read_pool_asset_state(&env, pool_id, &asset)
        .expect("Asset state not initialized");
    let caps = storage::read_pool_asset_caps(&env, pool_id, &asset);
    if caps.borrow_cap > 0 && state.total_borrows + amount > caps.borrow_cap {
        panic!("borrow: exceeds borrow cap");
    }
    let total_liquidity = state.total_deposits - state.total_borrows;
    if total_liquidity < amount {
        panic!("borrow: insufficient liquidity");
    }

    let scaled_borrow = to_scaled(amount, state.borrow_index);
    state.total_borrows += amount;
    storage::write_pool_asset_state(&env, pool_id, &asset, &state);

    let user_borrow = storage::get_pool_user_borrow(&env, pool_id, &borrower, &asset);
    storage::set_pool_user_borrow(&env, pool_id, &borrower, &asset, user_borrow + scaled_borrow);

    let borrow_hf = health::get_pool_borrow_health_factor(&env, pool_id, &borrower);
    if borrow_hf < SCALE {
        panic!("borrow: exceeds borrowing power (LTV)");
    }

    let token_client = TokenClient::new(&env, &asset);
    token_client.transfer(&env.current_contract_address(), &borrower, &amount);

    env.events().publish(
        (Symbol::new(&env, "borrow"), pool_id, borrower, asset),
        amount,
    );
}
