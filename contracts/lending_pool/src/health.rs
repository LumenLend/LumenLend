use soroban_sdk::{Address, Env, IntoVal, Symbol, Val, Vec};

use crate::{
    accrual::{accrue_interest, from_scaled, to_scaled},
    external::LTokenClient,
    math::{mul_div, SCALE},
    storage,
    token::TokenClient,
};

fn compute_health_factor(env: &Env, user: &Address, use_ltv: bool) -> i128 {
    let asset_list = storage::get_asset_list(env).unwrap_or_else(|| Vec::new(env));

    let mut total_collateral_weighted: i128 = 0;
    let mut total_debt: i128 = 0;

    for asset in asset_list.iter() {
        let config = storage::read_asset_config(env, &asset).expect("Asset config not found");
        let state = storage::read_asset_state(env, &asset).expect("Asset state not found");

        let user_deposit = from_scaled(
            storage::get_user_deposit(env, user, &asset),
            state.deposit_index,
        );
        let user_borrow = from_scaled(
            storage::get_user_borrow(env, user, &asset),
            state.borrow_index,
        );

        let price = get_price(env, &asset);

        if user_deposit > 0 {
            let deposit_usd = mul_div(user_deposit, price, SCALE);
            let weight = if use_ltv {
                config.ltv
            } else {
                config.liquidation_threshold
            };
            total_collateral_weighted += mul_div(deposit_usd, weight as i128, 10_000);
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

/// Calculate user health factor using liquidation_threshold (18-decimal fixed point, 1e18 = 1.0).
pub fn get_health_factor(env: &Env, user: &Address) -> i128 {
    compute_health_factor(env, user, false)
}

/// Calculate user borrowing health factor using ltv (18-decimal fixed point, 1e18 = 1.0).
pub fn get_borrow_health_factor(env: &Env, user: &Address) -> i128 {
    compute_health_factor(env, user, true)
}

/// Get a user's current outstanding borrow balance including accrued interest.
pub fn get_user_borrow_actual(env: &Env, user: &Address, asset: &Address) -> i128 {
    let scaled = storage::get_user_borrow(env, user, asset);
    if scaled == 0 {
        return 0;
    }
    let state = storage::read_asset_state(env, asset).expect("Asset state not found");
    from_scaled(scaled, state.borrow_index)
}

/// Get total collateral USD value for a user.
pub fn get_total_collateral_usd(env: &Env, user: &Address) -> i128 {
    let asset_list = storage::get_asset_list(env).unwrap_or_else(|| Vec::new(env));
    let mut total: i128 = 0;

    for asset in asset_list.iter() {
        let state = storage::read_asset_state(env, &asset).expect("Asset state not found");
        let user_deposit = from_scaled(
            storage::get_user_deposit(env, user, &asset),
            state.deposit_index,
        );
        if user_deposit > 0 {
            let price = get_price(env, &asset);
            total += mul_div(user_deposit, price, SCALE);
        }
    }

    total
}

/// Get total debt USD value for a user.
pub fn get_total_debt_usd(env: &Env, user: &Address) -> i128 {
    let asset_list = storage::get_asset_list(env).unwrap_or_else(|| Vec::new(env));
    let mut total: i128 = 0;

    for asset in asset_list.iter() {
        let state = storage::read_asset_state(env, &asset).expect("Asset state not found");
        let user_borrow = from_scaled(
            storage::get_user_borrow(env, user, &asset),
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

/// Execute a liquidation on behalf of the LiquidationEngine.
///
/// - Accrues interest on both debt and collateral assets.
/// - Transfers `debt_amount` of `debt_asset` from `liquidator` to the pool.
/// - Reduces `borrower`'s debt in `debt_asset` by `debt_amount`.
/// - Moves `collateral_amount` of `collateral_asset` (and corresponding lTokens)
///   from `borrower` to `liquidator`.
pub fn execute_liquidation(
    env: &Env,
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

    accrue_interest(env, debt_asset);
    if collateral_asset != debt_asset {
        accrue_interest(env, collateral_asset);
    }

    let mut debt_state = storage::read_asset_state(env, debt_asset).expect("Debt asset not found");
    let borrower_scaled_debt = storage::get_user_borrow(env, borrower, debt_asset);
    let borrower_actual_debt = from_scaled(borrower_scaled_debt, debt_state.borrow_index);
    if borrower_actual_debt < debt_amount {
        panic!("execute_liquidation: debt exceeds borrower's outstanding borrow");
    }

    let collateral_config =
        storage::read_asset_config(env, collateral_asset).expect("Collateral asset not found");
    let collateral_state =
        storage::read_asset_state(env, collateral_asset).expect("Collateral asset state not found");
    let borrower_scaled_collateral = storage::get_user_deposit(env, borrower, collateral_asset);
    let borrower_actual_collateral =
        from_scaled(borrower_scaled_collateral, collateral_state.deposit_index);
    if borrower_actual_collateral < collateral_amount {
        panic!("execute_liquidation: collateral exceeds borrower's deposit");
    }

    // Pull debt tokens from the liquidator into the pool.
    let debt_token = TokenClient::new(env, debt_asset);
    debt_token.transfer_from(
        &env.current_contract_address(),
        liquidator,
        &env.current_contract_address(),
        &debt_amount,
    );

    // Update borrower debt and pool total_borrows.
    if debt_amount == borrower_actual_debt {
        storage::set_user_borrow(env, borrower, debt_asset, 0);
    } else {
        let scaled_repay = to_scaled(debt_amount, debt_state.borrow_index);
        storage::set_user_borrow(
            env,
            borrower,
            debt_asset,
            borrower_scaled_debt.saturating_sub(scaled_repay),
        );
    }
    debt_state.total_borrows = debt_state.total_borrows.saturating_sub(debt_amount);
    storage::write_asset_state(env, debt_asset, &debt_state);

    // Transfer collateral position and lTokens from borrower to liquidator.
    let scaled_seize = to_scaled(collateral_amount, collateral_state.deposit_index);
    if collateral_amount == borrower_actual_collateral {
        storage::set_user_deposit(env, borrower, collateral_asset, 0);
    } else {
        storage::set_user_deposit(
            env,
            borrower,
            collateral_asset,
            borrower_scaled_collateral.saturating_sub(scaled_seize),
        );
    }

    let liquidator_scaled = storage::get_user_deposit(env, liquidator, collateral_asset);
    storage::set_user_deposit(
        env,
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
