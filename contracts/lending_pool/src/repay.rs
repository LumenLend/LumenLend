use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest, from_scaled, to_scaled},
    storage,
    token::TokenClient,
};

/// Repay a borrow position (partial or full).
///
/// 1. Accrue interest first
/// 2. Cap repay amount at outstanding borrow (no over-repayment)
/// 3. Transfer `repay_amount` from `repayer` to contract
/// 4. Update `AssetState.total_borrows` and `UserBorrow`
/// 5. Emit event
pub fn repay(env: Env, repayer: Address, asset: Address, amount: i128) {
    repayer.require_auth();

    if amount <= 0 {
        panic!("repay: amount must be positive");
    }

    accrue_interest(&env, &asset);

    let mut state = storage::read_asset_state(&env, &asset).expect("Asset state not initialized");
    let user_scaled_borrow = storage::get_user_borrow(&env, &repayer, &asset);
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
    storage::write_asset_state(&env, &asset, &state);

    if repay_amount == user_actual_borrow {
        storage::set_user_borrow(&env, &repayer, &asset, 0);
    } else {
        let scaled_repay = to_scaled(repay_amount, state.borrow_index);
        let new_scaled = user_scaled_borrow.saturating_sub(scaled_repay);
        storage::set_user_borrow(&env, &repayer, &asset, new_scaled);
    }

    env.events().publish(
        (Symbol::new(&env, "repay"), repayer, asset),
        repay_amount,
    );
}
