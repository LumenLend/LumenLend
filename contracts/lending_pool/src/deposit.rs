use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest, to_scaled},
    external::LTokenClient,
    math::{mul_div, SCALE},
    storage,
    token::TokenClient,
};

/// Transfer `amount` of `asset` from `depositor` to the contract,
/// accrue interest first, then mint lTokens.
pub fn deposit(env: Env, depositor: Address, asset: Address, amount: i128) {
    depositor.require_auth();

    if amount <= 0 {
        panic!("deposit: amount must be positive");
    }

    accrue_interest(&env, &asset);

    let config = storage::read_asset_config(&env, &asset).expect("Asset not registered");
    if !config.is_active {
        panic!("deposit: asset not active");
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

    let mut state = storage::read_asset_state(&env, &asset).expect("Asset not registered");
    let scaled_deposit = to_scaled(amount, state.deposit_index);
    state.total_deposits += amount;
    storage::write_asset_state(&env, &asset, &state);

    let user_deposit = storage::get_user_deposit(&env, &depositor, &asset);
    storage::set_user_deposit(&env, &depositor, &asset, user_deposit + scaled_deposit);

    env.events().publish(
        (Symbol::new(&env, "deposit"), depositor, asset),
        amount,
    );
}
