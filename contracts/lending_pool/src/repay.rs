use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest_in_pool, from_scaled, to_scaled},
    storage,
    token::TokenClient,
};

/// Repay a borrow position (partial or full) within `pool_id`.
pub fn repay_in_pool(
    env: Env,
    pool_id: u32,
    repayer: Address,
    asset: Address,
    amount: i128,
) {
    repayer.require_auth();
    storage::require_pool_access(&env, pool_id, &repayer);

    if amount <= 0 {
        panic!("repay: amount must be positive");
    }

    accrue_interest_in_pool(&env, pool_id, &asset);

    let mut state = storage::read_pool_asset_state(&env, pool_id, &asset)
        .expect("Asset state not initialized");
    let user_scaled_borrow = storage::get_pool_user_borrow(&env, pool_id, &repayer, &asset);
    let user_actual_borrow = from_scaled(user_scaled_borrow, state.borrow_index);

    let repay_amount = amount.min(user_actual_borrow);
    if repay_amount == 0 {
        panic!("repay: no outstanding borrow to repay");
    }

    let token_client = TokenClient::new(&env, &asset);
    token_client.transfer_from(
        &env.current_contract_address(),
        &repayer,
        &env.current_contract_address(),
        &repay_amount,
    );

    state.total_borrows = state.total_borrows.saturating_sub(repay_amount);
    storage::write_pool_asset_state(&env, pool_id, &asset, &state);

    if repay_amount == user_actual_borrow {
        storage::set_pool_user_borrow(&env, pool_id, &repayer, &asset, 0);
    } else {
        let scaled_repay = to_scaled(repay_amount, state.borrow_index);
        let new_scaled = user_scaled_borrow.saturating_sub(scaled_repay);
        storage::set_pool_user_borrow(&env, pool_id, &repayer, &asset, new_scaled);
    }

    env.events().publish(
        (Symbol::new(&env, "repay"), pool_id, repayer, asset),
        repay_amount,
    );
}
