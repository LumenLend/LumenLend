use soroban_sdk::{Address, Env, Symbol};

use crate::{
    accrual::{accrue_interest_in_pool, from_scaled, to_scaled},
    health,
    math::mul_div,
    storage,
    token::TokenClient,
};

/// Deposit `amount` of `asset` into the pool's backstop insurance module.
/// Uses share-based accounting so any bad-debt drawdown is socialized pro-rata
/// across all backstop stakers.
pub fn deposit_backstop(
    env: Env,
    pool_id: u32,
    staker: Address,
    asset: Address,
    amount: i128,
) -> i128 {
    staker.require_auth();
    if amount <= 0 {
        panic!("backstop: amount must be positive");
    }
    storage::read_pool_asset_config(&env, pool_id, &asset).expect("Asset not registered");

    let token = TokenClient::new(&env, &asset);
    token.transfer_from(
        &env.current_contract_address(),
        &staker,
        &env.current_contract_address(),
        &amount,
    );

    let total_assets = storage::read_pool_backstop_assets(&env, pool_id, &asset);
    let total_shares = storage::read_pool_backstop_total_shares(&env, pool_id, &asset);

    let shares = if total_shares == 0 || total_assets == 0 {
        amount
    } else {
        mul_div(amount, total_shares, total_assets)
    };
    if shares <= 0 {
        panic!("backstop: minted shares must be positive");
    }

    storage::write_pool_backstop_assets(&env, pool_id, &asset, total_assets + amount);
    storage::write_pool_backstop_total_shares(&env, pool_id, &asset, total_shares + shares);

    let user_shares = storage::read_pool_backstop_user_shares(&env, pool_id, &staker, &asset);
    storage::write_pool_backstop_user_shares(
        &env,
        pool_id,
        &staker,
        &asset,
        user_shares + shares,
    );

    env.events().publish(
        (Symbol::new(&env, "backstop_deposit"), pool_id, staker, asset),
        amount,
    );

    shares
}

/// Withdraw `shares` from the pool's backstop insurance module, returning the
/// proportional underlying `asset` balance after any bad-debt drawdowns.
pub fn withdraw_backstop(
    env: Env,
    pool_id: u32,
    staker: Address,
    asset: Address,
    shares: i128,
) -> i128 {
    staker.require_auth();
    if shares <= 0 {
        panic!("backstop: shares must be positive");
    }

    let user_shares = storage::read_pool_backstop_user_shares(&env, pool_id, &staker, &asset);
    if shares > user_shares {
        panic!("backstop: insufficient shares");
    }

    let total_assets = storage::read_pool_backstop_assets(&env, pool_id, &asset);
    let total_shares = storage::read_pool_backstop_total_shares(&env, pool_id, &asset);
    if total_shares == 0 {
        panic!("backstop: empty pool");
    }

    let amount = mul_div(shares, total_assets, total_shares);

    storage::write_pool_backstop_user_shares(
        &env,
        pool_id,
        &staker,
        &asset,
        user_shares - shares,
    );
    storage::write_pool_backstop_total_shares(&env, pool_id, &asset, total_shares - shares);
    storage::write_pool_backstop_assets(&env, pool_id, &asset, total_assets - amount);

    if amount > 0 {
        let token = TokenClient::new(&env, &asset);
        token.transfer(&env.current_contract_address(), &staker, &amount);
    }

    env.events().publish(
        (Symbol::new(&env, "backstop_withdraw"), pool_id, staker, asset),
        amount,
    );

    amount
}

/// Cover an underwater borrower's uncollateralized bad debt using the pool's
/// waterfall:
/// 1. Accrued protocol reserves (`PoolReserve`).
/// 2. Backstop insurance stake pool (`PoolBackstopAssets`, socialized pro-rata).
/// 3. Any residual recorded in `PoolBadDebt`.
///
/// Only callable when the borrower's total collateral value in `pool_id` is zero.
/// Returns `(covered_by_reserve, covered_by_backstop, residual_bad_debt)`.
pub fn cover_bad_debt(
    env: Env,
    pool_id: u32,
    borrower: Address,
    debt_asset: Address,
    debt_amount: i128,
) -> (i128, i128, i128) {
    if debt_amount <= 0 {
        panic!("bad_debt: amount must be positive");
    }

    accrue_interest_in_pool(&env, pool_id, &debt_asset);

    let collateral_usd = health::get_pool_total_collateral_usd(&env, pool_id, &borrower);
    if collateral_usd > 0 {
        panic!("bad_debt: borrower still has collateral");
    }

    let mut state =
        storage::read_pool_asset_state(&env, pool_id, &debt_asset).expect("Asset not found");
    let borrower_scaled = storage::get_pool_user_borrow(&env, pool_id, &borrower, &debt_asset);
    let borrower_actual = from_scaled(borrower_scaled, state.borrow_index);
    if borrower_actual <= 0 {
        panic!("bad_debt: no outstanding debt");
    }

    let to_cover = if debt_amount > borrower_actual {
        borrower_actual
    } else {
        debt_amount
    };

    // 1. Draw from protocol reserves.
    let reserve = storage::read_pool_reserve(&env, pool_id, &debt_asset);
    let from_reserve = if reserve >= to_cover {
        to_cover
    } else {
        reserve
    };
    if from_reserve > 0 {
        storage::write_pool_reserve(&env, pool_id, &debt_asset, reserve - from_reserve);
    }

    let after_reserve = to_cover - from_reserve;

    // 2. Draw from backstop insurance stake pool (socialized pro-rata via shares).
    let backstop = storage::read_pool_backstop_assets(&env, pool_id, &debt_asset);
    let from_backstop = if backstop >= after_reserve {
        after_reserve
    } else {
        backstop
    };
    if from_backstop > 0 {
        storage::write_pool_backstop_assets(&env, pool_id, &debt_asset, backstop - from_backstop);
    }

    // 3. Record any remaining uncovered bad debt.
    let residual = after_reserve - from_backstop;
    if residual > 0 {
        let prev_bad_debt = storage::read_pool_bad_debt(&env, pool_id, &debt_asset);
        storage::write_pool_bad_debt(&env, pool_id, &debt_asset, prev_bad_debt + residual);
    }

    // Reduce borrower's debt and pool total_borrows.
    if to_cover == borrower_actual {
        storage::set_pool_user_borrow(&env, pool_id, &borrower, &debt_asset, 0);
    } else {
        let scaled_cover = to_scaled(to_cover, state.borrow_index);
        storage::set_pool_user_borrow(
            &env,
            pool_id,
            &borrower,
            &debt_asset,
            borrower_scaled.saturating_sub(scaled_cover),
        );
    }
    state.total_borrows = state.total_borrows.saturating_sub(to_cover);
    storage::write_pool_asset_state(&env, pool_id, &debt_asset, &state);

    env.events().publish(
        (Symbol::new(&env, "bad_debt_covered"), pool_id, borrower, debt_asset),
        (from_reserve, from_backstop, residual),
    );

    (from_reserve, from_backstop, residual)
}
