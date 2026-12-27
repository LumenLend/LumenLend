#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, IntoVal, Symbol, Val, Vec};

pub mod calculator;

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataKey {
    Admin,
    LendingPool,
    SwapAdapter,
}

const SCALE: i128 = 1_000_000_000_000_000_000;

pub trait LiquidationEngineTrait {
    fn initialize(env: Env, lending_pool: Address);

    fn initialize_with_admin(env: Env, admin: Address, lending_pool: Address);

    /// Configure the SwapAdapter contract address. Admin only (fail-closed).
    fn set_swap_adapter(env: Env, adapter: Address);

    fn get_swap_adapter(env: Env) -> Option<Address>;

    fn liquidate(
        env: Env,
        liquidator: Address,
        borrower: Address,
        debt_asset: Address,
        collateral_asset: Address,
        debt_amount: i128,
    );

    /// Swap-assisted liquidation (direct 2-token hop): seizes collateral from the pool,
    /// swaps it via SwapAdapter into `debt_asset`, repays the pool, and transfers
    /// any surplus profit to `liquidator`.
    fn liquidate_with_swap(
        env: Env,
        liquidator: Address,
        borrower: Address,
        debt_asset: Address,
        collateral_asset: Address,
        debt_amount: i128,
        min_debt_out: i128,
    ) -> i128;

    /// Multi-hop swap-assisted liquidation along an explicit DEX `path`
    /// (e.g. `[USTRY, USDC, EURC]` or `[BRLT, USDC, XLM]`).
    fn liquidate_with_swap_path(
        env: Env,
        liquidator: Address,
        borrower: Address,
        debt_asset: Address,
        collateral_asset: Address,
        path: Vec<Address>,
        debt_amount: i128,
        min_debt_out: i128,
    ) -> i128;

    fn is_liquidatable(env: Env, borrower: Address) -> bool;

    fn max_liquidatable_amount(env: Env, borrower: Address, debt_asset: Address) -> i128;
}

#[contract]
pub struct LiquidationEngine;

#[contractimpl]
impl LiquidationEngineTrait for LiquidationEngine {
    fn initialize(env: Env, lending_pool: Address) {
        let storage = env.storage().instance();
        if storage.has(&DataKey::LendingPool) {
            panic!("LiquidationEngine: already initialized");
        }
        storage.set(&DataKey::LendingPool, &lending_pool);
    }

    fn initialize_with_admin(env: Env, admin: Address, lending_pool: Address) {
        Self::initialize(env.clone(), lending_pool);
        env.storage().instance().set(&DataKey::Admin, &admin);
    }

    fn set_swap_adapter(env: Env, adapter: Address) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("LiquidationEngine: admin not set");
        admin.require_auth();
        env.storage().instance().set(&DataKey::SwapAdapter, &adapter);
    }

    fn get_swap_adapter(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::SwapAdapter)
    }

    fn liquidate(
        env: Env,
        liquidator: Address,
        borrower: Address,
        debt_asset: Address,
        collateral_asset: Address,
        debt_amount: i128,
    ) {
        liquidator.require_auth();

        let (lp, actual_debt, collateral_to_seize) = Self::prepare_liquidation(
            &env,
            &borrower,
            &debt_asset,
            &collateral_asset,
            debt_amount,
        );

        Self::invoke_execute_liquidation(
            &env,
            &lp,
            &liquidator,
            &borrower,
            &debt_asset,
            &collateral_asset,
            &actual_debt,
            &collateral_to_seize,
        );

        env.events().publish(
            (Symbol::new(&env, "liquidation"), liquidator, borrower),
            actual_debt,
        );
    }

    fn liquidate_with_swap(
        env: Env,
        liquidator: Address,
        borrower: Address,
        debt_asset: Address,
        collateral_asset: Address,
        debt_amount: i128,
        min_debt_out: i128,
    ) -> i128 {
        let mut path = Vec::new(&env);
        path.push_back(collateral_asset.clone());
        path.push_back(debt_asset.clone());
        Self::liquidate_with_swap_path(
            env,
            liquidator,
            borrower,
            debt_asset,
            collateral_asset,
            path,
            debt_amount,
            min_debt_out,
        )
    }

    fn liquidate_with_swap_path(
        env: Env,
        liquidator: Address,
        borrower: Address,
        debt_asset: Address,
        collateral_asset: Address,
        path: Vec<Address>,
        debt_amount: i128,
        min_debt_out: i128,
    ) -> i128 {
        liquidator.require_auth();

        if path.len() < 2 {
            panic!("LiquidationEngine: swap path must contain at least 2 tokens");
        }
        if path.get(0).unwrap() != collateral_asset {
            panic!("LiquidationEngine: swap path must start with collateral asset");
        }
        if path.get(path.len() - 1).unwrap() != debt_asset {
            panic!("LiquidationEngine: swap path must end with debt asset");
        }

        let adapter: Address = env
            .storage()
            .instance()
            .get(&DataKey::SwapAdapter)
            .expect("LiquidationEngine: swap adapter not set");

        let (lp, actual_debt, collateral_to_seize) = Self::prepare_liquidation(
            &env,
            &borrower,
            &debt_asset,
            &collateral_asset,
            debt_amount,
        );

        let engine_addr = env.current_contract_address();

        // 1. Flash-seize collateral from LendingPool to this engine.
        Self::invoke_flash_seize(
            &env,
            &lp,
            &borrower,
            &collateral_asset,
            &collateral_to_seize,
            &engine_addr,
        );

        // 2. Swap collateral -> debt_asset via SwapAdapter (direct or multi-hop).
        let required_min = if min_debt_out > actual_debt {
            min_debt_out
        } else {
            actual_debt
        };
        let debt_received = if path.len() == 2 {
            Self::invoke_swap(
                &env,
                &adapter,
                &engine_addr,
                &collateral_asset,
                &debt_asset,
                &collateral_to_seize,
                &required_min,
            )
        } else {
            Self::invoke_swap_path(
                &env,
                &adapter,
                &engine_addr,
                &path,
                &collateral_to_seize,
                &required_min,
            )
        };
        if debt_received < actual_debt {
            panic!("LiquidationEngine: swap output insufficient to cover debt");
        }

        // 3. Settle the debt in LendingPool.
        Self::invoke_settle_debt(&env, &lp, &engine_addr, &borrower, &debt_asset, &actual_debt);

        // 4. Send surplus profit in debt_asset to the liquidator.
        let profit = debt_received - actual_debt;
        if profit > 0 {
            let args: Vec<Val> = (engine_addr, liquidator.clone(), profit).into_val(&env);
            env.invoke_contract::<()>(&debt_asset, &Symbol::new(&env, "transfer"), args);
        }

        env.events().publish(
            (Symbol::new(&env, "liquidation_swap"), liquidator, borrower),
            profit,
        );

        profit
    }

    fn is_liquidatable(env: Env, borrower: Address) -> bool {
        let lp: Address = env
            .storage()
            .instance()
            .get(&DataKey::LendingPool)
            .expect("LiquidationEngine: not initialized");
        Self::invoke_health_factor(&env, &lp, &borrower) < SCALE
    }

    fn max_liquidatable_amount(env: Env, borrower: Address, debt_asset: Address) -> i128 {
        let lp: Address = env
            .storage()
            .instance()
            .get(&DataKey::LendingPool)
            .expect("LiquidationEngine: not initialized");
        let outstanding = Self::invoke_get_user_borrow(&env, &lp, &borrower, &debt_asset);
        calculator::apply_close_factor(outstanding)
    }
}

impl LiquidationEngine {
    fn prepare_liquidation(
        env: &Env,
        borrower: &Address,
        debt_asset: &Address,
        collateral_asset: &Address,
        debt_amount: i128,
    ) -> (Address, i128, i128) {
        if debt_amount <= 0 {
            panic!("LiquidationEngine: debt amount must be positive");
        }

        let lp: Address = env
            .storage()
            .instance()
            .get(&DataKey::LendingPool)
            .expect("LiquidationEngine: not initialized");

        let hf = Self::invoke_health_factor(env, &lp, borrower);
        if hf >= SCALE {
            panic!("LiquidationEngine: position is not liquidatable");
        }

        let outstanding = Self::invoke_get_user_borrow(env, &lp, borrower, debt_asset);
        let max = calculator::apply_close_factor(outstanding);
        let actual_debt = if debt_amount > max { max } else { debt_amount };
        if actual_debt <= 0 {
            panic!("LiquidationEngine: no liquidatable debt");
        }

        let debt_price = Self::invoke_get_asset_price(env, &lp, debt_asset);
        let collateral_price = Self::invoke_get_asset_price(env, &lp, collateral_asset);
        let bonus = Self::invoke_get_asset_liquidation_bonus(env, &lp, collateral_asset);

        let collateral_to_seize = calculator::calculate_collateral_to_seize(
            actual_debt,
            debt_price,
            collateral_price,
            bonus,
        );

        (lp, actual_debt, collateral_to_seize)
    }

    fn invoke_health_factor(env: &Env, lp: &Address, user: &Address) -> i128 {
        let args: Vec<Val> = (user.clone(),).into_val(env);
        env.invoke_contract::<i128>(lp, &Symbol::new(env, "get_health_factor"), args)
    }

    fn invoke_get_user_borrow(env: &Env, lp: &Address, user: &Address, asset: &Address) -> i128 {
        let args: Vec<Val> = (user.clone(), asset.clone()).into_val(env);
        env.invoke_contract::<i128>(lp, &Symbol::new(env, "get_user_borrow"), args)
    }

    fn invoke_get_asset_price(env: &Env, lp: &Address, asset: &Address) -> i128 {
        let args: Vec<Val> = (asset.clone(),).into_val(env);
        env.invoke_contract::<i128>(lp, &Symbol::new(env, "get_asset_price"), args)
    }

    fn invoke_get_asset_liquidation_bonus(env: &Env, lp: &Address, asset: &Address) -> u32 {
        let args: Vec<Val> = (asset.clone(),).into_val(env);
        env.invoke_contract::<u32>(
            lp,
            &Symbol::new(env, "get_asset_liquidation_bonus"),
            args,
        )
    }

    fn invoke_execute_liquidation(
        env: &Env,
        lp: &Address,
        liquidator: &Address,
        borrower: &Address,
        debt_asset: &Address,
        collateral_asset: &Address,
        debt_amount: &i128,
        collateral_amount: &i128,
    ) {
        let args: Vec<Val> = (
            liquidator.clone(),
            borrower.clone(),
            debt_asset.clone(),
            collateral_asset.clone(),
            *debt_amount,
            *collateral_amount,
        )
            .into_val(env);
        env.invoke_contract::<()>(lp, &Symbol::new(env, "execute_liquidation"), args);
    }

    fn invoke_flash_seize(
        env: &Env,
        lp: &Address,
        borrower: &Address,
        collateral_asset: &Address,
        collateral_amount: &i128,
        recipient: &Address,
    ) {
        let args: Vec<Val> = (
            borrower.clone(),
            collateral_asset.clone(),
            *collateral_amount,
            recipient.clone(),
        )
            .into_val(env);
        env.invoke_contract::<()>(lp, &Symbol::new(env, "flash_seize_collateral"), args);
    }

    fn invoke_settle_debt(
        env: &Env,
        lp: &Address,
        payer: &Address,
        borrower: &Address,
        debt_asset: &Address,
        debt_amount: &i128,
    ) {
        let args: Vec<Val> = (
            payer.clone(),
            borrower.clone(),
            debt_asset.clone(),
            *debt_amount,
        )
            .into_val(env);
        env.invoke_contract::<()>(lp, &Symbol::new(env, "settle_liquidation_debt"), args);
    }

    fn invoke_swap(
        env: &Env,
        adapter: &Address,
        from: &Address,
        token_in: &Address,
        token_out: &Address,
        amount_in: &i128,
        min_amount_out: &i128,
    ) -> i128 {
        let args: Vec<Val> = (
            from.clone(),
            token_in.clone(),
            token_out.clone(),
            *amount_in,
            *min_amount_out,
        )
            .into_val(env);
        env.invoke_contract::<i128>(adapter, &Symbol::new(env, "swap"), args)
    }

    fn invoke_swap_path(
        env: &Env,
        adapter: &Address,
        from: &Address,
        path: &Vec<Address>,
        amount_in: &i128,
        min_amount_out: &i128,
    ) -> i128 {
        let args: Vec<Val> = (
            from.clone(),
            path.clone(),
            *amount_in,
            *min_amount_out,
        )
            .into_val(env);
        env.invoke_contract::<i128>(adapter, &Symbol::new(env, "swap_path"), args)
    }
}
