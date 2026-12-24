use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest, to_scaled},
    health,
    math::SCALE,
    storage,
    token::TokenClient,
};

/// Borrow an asset against existing collateral.
///
/// 1. Accrue interest first
/// 2. Check asset is active and has sufficient liquidity
/// 3. Record the new borrow in state
/// 4. Verify post-borrow LTV health factor remains >= 1e18 (1.0)
/// 5. Transfer `amount` of `asset` from contract to `borrower`
/// 6. Emit event
pub fn borrow(env: Env, borrower: Address, asset: Address, amount: i128) {
    borrower.require_auth();

    if amount <= 0 {
        panic!("borrow: amount must be positive");
    }

    accrue_interest(&env, &asset);

    let config = storage::read_asset_config(&env, &asset).expect("Asset not registered");
    if !config.is_active {
        panic!("borrow: asset not active");
    }

    let mut state = storage::read_asset_state(&env, &asset).expect("Asset state not initialized");
    let total_liquidity = state.total_deposits - state.total_borrows;
    if total_liquidity < amount {
        panic!("borrow: insufficient liquidity");
    }

    let scaled_borrow = to_scaled(amount, state.borrow_index);
    state.total_borrows += amount;
    storage::write_asset_state(&env, &asset, &state);

    let user_borrow = storage::get_user_borrow(&env, &borrower, &asset);
    storage::set_user_borrow(&env, &borrower, &asset, user_borrow + scaled_borrow);

    // Enforce LTV limit against the updated debt position.
    let borrow_hf = health::get_borrow_health_factor(&env, &borrower);
    if borrow_hf < SCALE {
        panic!("borrow: exceeds borrowing power (LTV)");
    }

    let token_client = TokenClient::new(&env, &asset);
    token_client.transfer(&env.current_contract_address(), &borrower, &amount);

    env.events().publish(
        (Symbol::new(&env, "borrow"), borrower, asset),
        amount,
    );
}
