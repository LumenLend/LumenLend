use soroban_sdk::{Address, Env};

use crate::{
    external::InterestRateModelClient,
    math::{mul_div, SCALE},
    storage,
};

const SECONDS_PER_YEAR: i128 = 31_536_000;
const BPS_DENOMINATOR: i128 = 10_000;

/// Accrue interest on an asset within a specific pool before any state-changing operation.
pub fn accrue_interest_in_pool(env: &Env, pool_id: u32, asset: &Address) {
    let mut state =
        storage::read_pool_asset_state(env, pool_id, asset).expect("Asset not registered");
    let now = env.ledger().timestamp();
    let elapsed = now.saturating_sub(state.last_update_timestamp);

    if elapsed == 0 || state.total_deposits == 0 || state.total_borrows == 0 {
        state.last_update_timestamp = now;
        storage::write_pool_asset_state(env, pool_id, asset, &state);
        return;
    }

    let config =
        storage::read_pool_asset_config(env, pool_id, asset).expect("Asset config not found");
    let irm_address = storage::read_interest_rate_model(env).expect("IRM not set");
    let irm = InterestRateModelClient::new(env, &irm_address);

    let borrow_rate = irm.get_borrow_rate(&state.total_deposits, &state.total_borrows);
    let borrow_accrual = mul_div(borrow_rate, elapsed as i128, SECONDS_PER_YEAR);

    if borrow_accrual == 0 {
        state.last_update_timestamp = now;
        storage::write_pool_asset_state(env, pool_id, asset, &state);
        return;
    }

    let interest_earned = mul_div(state.total_borrows, borrow_accrual, SCALE);
    let reserve_cut = mul_div(interest_earned, config.reserve_factor as i128, BPS_DENOMINATOR);
    let depositor_interest = interest_earned - reserve_cut;

    if reserve_cut > 0 {
        let prev_reserve = storage::read_pool_reserve(env, pool_id, asset);
        storage::write_pool_reserve(env, pool_id, asset, prev_reserve + reserve_cut);
    }

    let deposit_accrual = mul_div(depositor_interest, SCALE, state.total_deposits);

    state.borrow_index = mul_div(state.borrow_index, SCALE + borrow_accrual, SCALE);
    state.deposit_index = mul_div(state.deposit_index, SCALE + deposit_accrual, SCALE);
    state.total_borrows += interest_earned;
    state.total_deposits += depositor_interest;
    state.last_update_timestamp = now;

    storage::write_pool_asset_state(env, pool_id, asset, &state);
}

/// Convert an underlying amount to index-normalized shares.
pub fn to_scaled(amount: i128, index: i128) -> i128 {
    mul_div(amount, SCALE, index)
}

/// Convert index-normalized shares back to the current underlying amount.
pub fn from_scaled(scaled: i128, index: i128) -> i128 {
    mul_div(scaled, index, SCALE)
}
