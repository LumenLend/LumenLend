use soroban_sdk::{Address, Env, IntoVal, Symbol, Val, Vec};

use crate::{
    accrual::{accrue_interest_in_pool, from_scaled, to_scaled},
    external::LTokenClient,
    math::{mul_div, SCALE},
    storage::{self, DEFAULT_POOL_ID},
    token::TokenClient,
};

fn compute_pool_health_factor(env: &Env, pool_id: u32, user: &Address, use_ltv: bool) -> i128 {
    let asset_list = storage::get_pool_asset_list(env, pool_id).unwrap_or_else(|| Vec::new(env));

    let mut total_collateral_weighted: i128 = 0;
    let mut total_debt: i128 = 0;

    for asset in asset_list.iter() {
        let config = storage::read_pool_asset_config(env, pool_id, &asset)
            .expect("Asset config not found");
        let state = storage::read_pool_asset_state(env, pool_id, &asset)
            .expect("Asset state not found");

        let user_deposit = from_scaled(
            storage::get_pool_user_deposit(env, pool_id, user, &asset),
            state.deposit_index,
        );
        let user_borrow = from_scaled(
            storage::get_pool_user_borrow(env, pool_id, user, &asset),
            state.borrow_index,
        );

        let price = get_price(env, &asset);

        if user_deposit > 0 {
            let deposit_usd = mul_div(user_deposit, price, SCALE);
            let base_weight = if use_ltv {
                config.ltv
            } else {
                config.liquidation_threshold
            };
            let haircut = storage::read_pool_fx_risk_config(env, pool_id, &asset)
                .map(|fx| fx.fx_volatility_haircut_bps)
                .unwrap_or(0);
            let effective_weight = base_weight.saturating_sub(haircut);
            total_collateral_weighted += mul_div(deposit_usd, effective_weight as i128, 10_000);
        }

        if user_borrow > 0 {
            total_debt += mul_div(user_borrow, price, SCALE);
        }
    }

    if total_debt == 0 {
        return i128::MAX;
    }

    mul_div(total_collateral_weighted, SCALE, total_debt)
}

pub fn get_pool_health_factor(env: &Env, pool_id: u32, user: &Address) -> i128 {
    compute_pool_health_factor(env, pool_id, user, false)
}

pub fn get_pool_borrow_health_factor(env: &Env, pool_id: u32, user: &Address) -> i128 {
    compute_pool_health_factor(env, pool_id, user, true)
}

pub fn get_pool_user_borrow_actual(
    env: &Env,
    pool_id: u32,
    user: &Address,
    asset: &Address,
) -> i128 {
    let scaled = storage::get_pool_user_borrow(env, pool_id, user, asset);
    if scaled == 0 {
        return 0;
    }
    let state = storage::read_pool_asset_state(env, pool_id, asset).expect("Asset state not found");
    from_scaled(scaled, state.borrow_index)
}

pub fn get_pool_total_collateral_usd(env: &Env, pool_id: u32, user: &Address) -> i128 {
    let asset_list = storage::get_pool_asset_list(env, pool_id).unwrap_or_else(|| Vec::new(env));
    let mut total: i128 = 0;

    for asset in asset_list.iter() {
        let state = storage::read_pool_asset_state(env, pool_id, &asset)
            .expect("Asset state not found");
        let user_deposit = from_scaled(
            storage::get_pool_user_deposit(env, pool_id, user, &asset),
            state.deposit_index,
        );
        if user_deposit > 0 {
            let price = get_price(env, &asset);
            total += mul_div(user_deposit, price, SCALE);
        }
    }

    total
}

pub fn get_pool_total_debt_usd(env: &Env, pool_id: u32, user: &Address) -> i128 {
    let asset_list = storage::get_pool_asset_list(env, pool_id).unwrap_or_else(|| Vec::new(env));
    let mut total: i128 = 0;

    for asset in asset_list.iter() {
        let state = storage::read_pool_asset_state(env, pool_id, &asset)
            .expect("Asset state not found");
        let user_borrow = from_scaled(
            storage::get_pool_user_borrow(env, pool_id, user, &asset),
            state.borrow_index,
        );
        if user_borrow > 0 {
            let price = get_price(env, &asset);
            total += mul_div(user_borrow, price, SCALE);
        }
    }

    total
}

/// Get the USD price of an asset (18-decimal fixed point) from the configured PriceOracle.
pub fn get_price(env: &Env, asset: &Address) -> i128 {
    let oracle = storage::read_oracle(env).expect("LendingPool: oracle not set");
    let args: Vec<Val> = (asset.clone(),).into_val(env);
    env.invoke_contract::<i128>(&oracle, &Symbol::new(env, "get_price"), args)
}

/// Get the observed market liquidity (18-decimal USD) from the configured PriceOracle.
pub fn get_asset_liquidity(env: &Env, asset: &Address) -> i128 {
    let oracle = storage::read_oracle(env).expect("LendingPool: oracle not set");
    let args: Vec<Val> = (asset.clone(),).into_val(env);
    env.invoke_contract::<i128>(&oracle, &Symbol::new(env, "get_asset_liquidity"), args)
}

/// Execute a liquidation within a specific pool on behalf of the LiquidationEngine.
pub fn execute_liquidation_in_pool(
    env: &Env,
    pool_id: u32,
    liquidator: &Address,
    borrower: &Address,
    debt_asset: &Address,
    collateral_asset: &Address,
    debt_amount: i128,
    collateral_amount: i128,
) {
    if debt_amount <= 0 || collateral_amount <= 0 {
        panic!("execute_liquidation: amounts must be positive");
    }

    storage::require_pool_access(env, pool_id, liquidator);

    accrue_interest_in_pool(env, pool_id, debt_asset);
    if collateral_asset != debt_asset {
        accrue_interest_in_pool(env, pool_id, collateral_asset);
    }

    let mut debt_state =
        storage::read_pool_asset_state(env, pool_id, debt_asset).expect("Debt asset not found");
    let borrower_scaled_debt = storage::get_pool_user_borrow(env, pool_id, borrower, debt_asset);
    let borrower_actual_debt = from_scaled(borrower_scaled_debt, debt_state.borrow_index);
    if borrower_actual_debt < debt_amount {
        panic!("execute_liquidation: debt exceeds borrower's outstanding borrow");
    }

    let collateral_config = storage::read_pool_asset_config(env, pool_id, collateral_asset)
        .expect("Collateral asset not found");
    let collateral_state = storage::read_pool_asset_state(env, pool_id, collateral_asset)
        .expect("Collateral asset state not found");
    let borrower_scaled_collateral =
        storage::get_pool_user_deposit(env, pool_id, borrower, collateral_asset);
    let borrower_actual_collateral =
        from_scaled(borrower_scaled_collateral, collateral_state.deposit_index);
    if borrower_actual_collateral < collateral_amount {
        panic!("execute_liquidation: collateral exceeds borrower's deposit");
    }

    let debt_token = TokenClient::new(env, debt_asset);
    debt_token.transfer_from(
        &env.current_contract_address(),
        liquidator,
        &env.current_contract_address(),
        &debt_amount,
    );

    if debt_amount == borrower_actual_debt {
        storage::set_pool_user_borrow(env, pool_id, borrower, debt_asset, 0);
    } else {
        let scaled_repay = to_scaled(debt_amount, debt_state.borrow_index);
        storage::set_pool_user_borrow(
            env,
            pool_id,
            borrower,
            debt_asset,
            borrower_scaled_debt.saturating_sub(scaled_repay),
        );
    }
    debt_state.total_borrows = debt_state.total_borrows.saturating_sub(debt_amount);
    storage::write_pool_asset_state(env, pool_id, debt_asset, &debt_state);

    let scaled_seize = to_scaled(collateral_amount, collateral_state.deposit_index);
    if collateral_amount == borrower_actual_collateral {
        storage::set_pool_user_deposit(env, pool_id, borrower, collateral_asset, 0);
    } else {
        storage::set_pool_user_deposit(
            env,
            pool_id,
            borrower,
            collateral_asset,
            borrower_scaled_collateral.saturating_sub(scaled_seize),
        );
    }

    let liquidator_scaled =
        storage::get_pool_user_deposit(env, pool_id, liquidator, collateral_asset);
    storage::set_pool_user_deposit(
        env,
        pool_id,
        liquidator,
        collateral_asset,
        liquidator_scaled + scaled_seize,
    );

    let ltoken_client = LTokenClient::new(env, &collateral_config.ltoken_address);
    let exchange_rate = ltoken_client.exchange_rate();
    let ltoken_amount = mul_div(collateral_amount, SCALE, exchange_rate);
    ltoken_client.burn(borrower, &ltoken_amount);
    ltoken_client.mint(liquidator, &ltoken_amount);
}

pub fn execute_liquidation(
    env: &Env,
    liquidator: &Address,
    borrower: &Address,
    debt_asset: &Address,
    collateral_asset: &Address,
    debt_amount: i128,
    collateral_amount: i128,
) {
    execute_liquidation_in_pool(
        env,
        DEFAULT_POOL_ID,
        liquidator,
        borrower,
        debt_asset,
        collateral_asset,
        debt_amount,
        collateral_amount,
    );
}

/// Seize `collateral_amount` of `collateral_asset` from `borrower` and transfer
/// the underlying tokens to `recipient` (for swap-assisted liquidation).
pub fn flash_seize_collateral(
    env: &Env,
    borrower: &Address,
    collateral_asset: &Address,
    collateral_amount: i128,
    recipient: &Address,
) {
    if collateral_amount <= 0 {
        panic!("flash_seize_collateral: amount must be positive");
    }

    accrue_interest_in_pool(env, DEFAULT_POOL_ID, collateral_asset);

    let config = storage::read_pool_asset_config(env, DEFAULT_POOL_ID, collateral_asset)
        .expect("Collateral asset not found");
    let mut state = storage::read_pool_asset_state(env, DEFAULT_POOL_ID, collateral_asset)
        .expect("Collateral asset state not found");

    let borrower_scaled =
        storage::get_pool_user_deposit(env, DEFAULT_POOL_ID, borrower, collateral_asset);
    let borrower_actual = from_scaled(borrower_scaled, state.deposit_index);
    if borrower_actual < collateral_amount {
        panic!("flash_seize_collateral: exceeds borrower deposit");
    }

    let available_liquidity = state.total_deposits - state.total_borrows;
    if available_liquidity < collateral_amount {
        panic!("flash_seize_collateral: insufficient pool liquidity");
    }

    if collateral_amount == borrower_actual {
        storage::set_pool_user_deposit(env, DEFAULT_POOL_ID, borrower, collateral_asset, 0);
    } else {
        let scaled_seize = to_scaled(collateral_amount, state.deposit_index);
        storage::set_pool_user_deposit(
            env,
            DEFAULT_POOL_ID,
            borrower,
            collateral_asset,
            borrower_scaled.saturating_sub(scaled_seize),
        );
    }

    state.total_deposits = state.total_deposits.saturating_sub(collateral_amount);
    storage::write_pool_asset_state(env, DEFAULT_POOL_ID, collateral_asset, &state);

    let ltoken_client = LTokenClient::new(env, &config.ltoken_address);
    let exchange_rate = ltoken_client.exchange_rate();
    let ltoken_amount = mul_div(collateral_amount, SCALE, exchange_rate);
    ltoken_client.burn(borrower, &ltoken_amount);

    let collateral_token = TokenClient::new(env, collateral_asset);
    collateral_token.transfer(&env.current_contract_address(), recipient, &collateral_amount);
}

/// Pull `debt_amount` of `debt_asset` from `payer` and reduce `borrower`'s debt.
pub fn settle_liquidation_debt(
    env: &Env,
    payer: &Address,
    borrower: &Address,
    debt_asset: &Address,
    debt_amount: i128,
) {
    if debt_amount <= 0 {
        panic!("settle_liquidation_debt: amount must be positive");
    }

    accrue_interest_in_pool(env, DEFAULT_POOL_ID, debt_asset);

    let mut debt_state = storage::read_pool_asset_state(env, DEFAULT_POOL_ID, debt_asset)
        .expect("Debt asset not found");
    let borrower_scaled_debt =
        storage::get_pool_user_borrow(env, DEFAULT_POOL_ID, borrower, debt_asset);
    let borrower_actual_debt = from_scaled(borrower_scaled_debt, debt_state.borrow_index);
    if borrower_actual_debt < debt_amount {
        panic!("settle_liquidation_debt: debt exceeds borrower's outstanding borrow");
    }

    let debt_token = TokenClient::new(env, debt_asset);
    debt_token.transfer_from(
        &env.current_contract_address(),
        payer,
        &env.current_contract_address(),
        &debt_amount,
    );

    if debt_amount == borrower_actual_debt {
        storage::set_pool_user_borrow(env, DEFAULT_POOL_ID, borrower, debt_asset, 0);
    } else {
        let scaled_repay = to_scaled(debt_amount, debt_state.borrow_index);
        storage::set_pool_user_borrow(
            env,
            DEFAULT_POOL_ID,
            borrower,
            debt_asset,
            borrower_scaled_debt.saturating_sub(scaled_repay),
        );
    }

    debt_state.total_borrows = debt_state.total_borrows.saturating_sub(debt_amount);
    storage::write_pool_asset_state(env, DEFAULT_POOL_ID, debt_asset, &debt_state);
}
