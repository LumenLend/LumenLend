#![no_std]

use soroban_sdk::{contract, contractimpl, Address, Env};

pub mod accrual;
pub mod backstop;
pub mod borrow;
pub mod deposit;
pub mod external;
pub mod health;
pub mod math;
pub mod repay;
pub mod storage;
pub mod token;
pub mod withdraw;

use storage::{
    read_pool_asset_config, AssetCaps, DataKey, FxRiskConfig, PoolConfig, PoolMetadata,
    DEFAULT_POOL_ID,
};

#[contract]
pub struct LendingPool;

pub trait LendingPoolTrait {
    /// Initialize the pool with supported assets and config.
    fn initialize(
        env: Env,
        admin: Address,
        oracle: Address,
        interest_rate_model: Address,
    );

    /// Create a new isolated lending pool (admin only). Returns the new `pool_id`.
    fn create_pool(env: Env, is_permissioned: bool) -> u32;

    /// Add or remove an allowlisted address for a permissioned pool (admin only).
    fn set_pool_member(env: Env, pool_id: u32, member: Address, allowed: bool);

    /// Returns whether `member` is allowlisted in `pool_id`.
    fn is_pool_member(env: Env, pool_id: u32, member: Address) -> bool;

    /// Set compliance / asset-class metadata for a pool (admin only).
    fn set_pool_metadata(env: Env, pool_id: u32, metadata: PoolMetadata);

    /// Returns compliance / asset-class metadata for a pool, if configured.
    fn get_pool_metadata(env: Env, pool_id: u32) -> Option<PoolMetadata>;

    /// Freeze or unfreeze a pool (admin emergency circuit breaker).
    fn set_pool_frozen(env: Env, pool_id: u32, frozen: bool);

    /// Set supply and borrow caps for an asset within a pool (admin only; 0 = unlimited).
    fn set_pool_asset_caps(
        env: Env,
        pool_id: u32,
        asset: Address,
        supply_cap: i128,
        borrow_cap: i128,
    );

    /// Returns the supply and borrow caps for an asset within a pool.
    fn get_pool_asset_caps(env: Env, pool_id: u32, asset: Address) -> AssetCaps;

    /// Set the dynamic liquidity-fed supply cap ratio (in bps of oracle-reported USD liquidity).
    /// Admin only; 0 = disabled.
    fn set_pool_liquidity_cap_bps(env: Env, pool_id: u32, asset: Address, cap_bps: u32);

    /// Returns the effective supply cap (min of static cap and dynamic liquidity-fed cap).
    fn get_effective_supply_cap(env: Env, pool_id: u32, asset: Address) -> i128;

    /// Deposit `amount` of `asset` into the pool's backstop insurance module. Returns minted shares.
    fn deposit_backstop(
        env: Env,
        pool_id: u32,
        staker: Address,
        asset: Address,
        amount: i128,
    ) -> i128;

    /// Withdraw `shares` from the pool's backstop insurance module. Returns underlying amount.
    fn withdraw_backstop(
        env: Env,
        pool_id: u32,
        staker: Address,
        asset: Address,
        shares: i128,
    ) -> i128;

    /// Cover uncollateralized bad debt using the reserve -> backstop -> bad-debt waterfall.
    /// Returns `(from_reserve, from_backstop, residual_bad_debt)`.
    fn cover_bad_debt(
        env: Env,
        pool_id: u32,
        borrower: Address,
        debt_asset: Address,
        debt_amount: i128,
    ) -> (i128, i128, i128);

    /// Returns total assets held in the pool's backstop module for `asset`.
    fn get_backstop_balance(env: Env, pool_id: u32, asset: Address) -> i128;

    /// Returns a staker's backstop share balance for `asset` in `pool_id`.
    fn get_user_backstop_shares(env: Env, pool_id: u32, staker: Address, asset: Address) -> i128;

    /// Returns accrued protocol reserves for `asset` in `pool_id`.
    fn get_pool_reserve(env: Env, pool_id: u32, asset: Address) -> i128;

    /// Returns cumulative uncovered bad debt for `asset` in `pool_id`.
    fn get_pool_bad_debt(env: Env, pool_id: u32, asset: Address) -> i128;

    /// Configure anchor-specific FX / RWA risk parameters for an asset in a pool (admin only).
    fn set_pool_fx_risk_config(env: Env, pool_id: u32, asset: Address, config: FxRiskConfig);

    /// Returns FX / RWA risk parameters for an asset in a pool, if configured.
    fn get_pool_fx_risk_config(env: Env, pool_id: u32, asset: Address) -> Option<FxRiskConfig>;

    /// Deposit an asset into the default pool (pool 0).
    fn deposit(env: Env, depositor: Address, asset: Address, amount: i128);

    /// Deposit an asset into a specific isolated pool.
    fn deposit_in_pool(env: Env, pool_id: u32, depositor: Address, asset: Address, amount: i128);

    /// Borrow an asset against existing collateral in the default pool.
    fn borrow(env: Env, borrower: Address, asset: Address, amount: i128);

    /// Borrow an asset against existing collateral in a specific isolated pool.
    fn borrow_in_pool(env: Env, pool_id: u32, borrower: Address, asset: Address, amount: i128);

    /// Repay a borrow position in the default pool.
    fn repay(env: Env, repayer: Address, asset: Address, amount: i128);

    /// Repay a borrow position in a specific isolated pool.
    fn repay_in_pool(env: Env, pool_id: u32, repayer: Address, asset: Address, amount: i128);

    /// Withdraw deposited collateral from the default pool.
    fn withdraw(env: Env, withdrawer: Address, asset: Address, amount: i128);

    /// Withdraw deposited collateral from a specific isolated pool.
    fn withdraw_in_pool(env: Env, pool_id: u32, withdrawer: Address, asset: Address, amount: i128);

    /// Returns user health factor in the default pool (18-decimal, 1e18 = 1.0).
    fn get_health_factor(env: Env, user: Address) -> i128;

    /// Returns user health factor in a specific isolated pool.
    fn get_pool_health_factor(env: Env, pool_id: u32, user: Address) -> i128;

    /// Returns user's total collateral value in USD in the default pool.
    fn get_total_collateral_usd(env: Env, user: Address) -> i128;

    /// Returns user's total collateral value in USD in a specific pool.
    fn get_pool_total_collateral_usd(env: Env, pool_id: u32, user: Address) -> i128;

    /// Returns user's total debt value in USD in the default pool.
    fn get_total_debt_usd(env: Env, user: Address) -> i128;

    /// Returns user's total debt value in USD in a specific pool.
    fn get_pool_total_debt_usd(env: Env, pool_id: u32, user: Address) -> i128;

    /// Returns the total number of created pools (including default pool 0).
    fn get_pool_count(env: Env) -> u32;

    /// Returns `(total_deposits, total_borrows)` for `asset` in `pool_id`.
    fn get_pool_asset_totals(env: Env, pool_id: u32, asset: Address) -> (i128, i128);

    /// Add a new supported asset to the default pool (admin only).
    fn add_asset(
        env: Env,
        asset: Address,
        ltoken_address: Address,
        ltv: u32,
        liquidation_threshold: u32,
        liquidation_bonus: u32,
        reserve_factor: u32,
    );

    /// Add a new supported asset to a specific isolated pool (admin only).
    fn add_pool_asset(
        env: Env,
        pool_id: u32,
        asset: Address,
        ltoken_address: Address,
        ltv: u32,
        liquidation_threshold: u32,
        liquidation_bonus: u32,
        reserve_factor: u32,
    );

    /// Set the LiquidationEngine contract address (admin only).
    fn set_liquidation_engine(env: Env, engine: Address);

    /// Propose a new admin (step 1 of 2-step transfer, current admin only).
    fn propose_admin(env: Env, new_admin: Address);

    /// Accept the pending admin role (step 2 of 2-step transfer).
    fn accept_admin(env: Env);

    /// Propose a new PriceOracle with a 24-hour timelock (admin only).
    fn propose_oracle(env: Env, new_oracle: Address);

    /// Execute a pending PriceOracle update after its timelock has elapsed (admin only).
    fn execute_oracle_update(env: Env);

    /// Execute a liquidation in the default pool. Callable only by LiquidationEngine.
    fn execute_liquidation(
        env: Env,
        liquidator: Address,
        borrower: Address,
        debt_asset: Address,
        collateral_asset: Address,
        debt_amount: i128,
        collateral_amount: i128,
    );

    /// Seize underlying collateral to `recipient` for swap-assisted liquidation.
    /// Callable only by the registered LiquidationEngine.
    fn flash_seize_collateral(
        env: Env,
        borrower: Address,
        collateral_asset: Address,
        collateral_amount: i128,
        recipient: Address,
    );

    /// Settle repaid debt from `payer` during swap-assisted liquidation.
    /// Callable only by the registered LiquidationEngine.
    fn settle_liquidation_debt(
        env: Env,
        payer: Address,
        borrower: Address,
        debt_asset: Address,
        debt_amount: i128,
    );

    /// Returns a user's outstanding borrow for an asset in the default pool.
    fn get_user_borrow(env: Env, user: Address, asset: Address) -> i128;

    /// Returns the USD price of an asset in 18-decimal fixed-point.
    fn get_asset_price(env: Env, asset: Address) -> i128;

    /// Returns the liquidation bonus (basis points) for an asset in the default pool.
    fn get_asset_liquidation_bonus(env: Env, asset: Address) -> u32;
}

#[contractimpl]
impl LendingPoolTrait for LendingPool {
    fn initialize(
        env: Env,
        admin: Address,
        oracle: Address,
        interest_rate_model: Address,
    ) {
        let storage = env.storage().instance();
        if storage.has(&DataKey::Admin) {
            panic!("LendingPool: already initialized");
        }
        storage.set(&DataKey::Admin, &admin);
        storage.set(&DataKey::Oracle, &oracle);
        storage.set(&DataKey::InterestRateModel, &interest_rate_model);
        storage::write_pool_config(
            &env,
            DEFAULT_POOL_ID,
            &PoolConfig {
                is_permissioned: false,
                is_active: true,
            },
        );
        storage::write_next_pool_id(&env, 1);
    }

    fn create_pool(env: Env, is_permissioned: bool) -> u32 {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();

        let pool_id = storage::read_next_pool_id(&env);
        storage::write_pool_config(
            &env,
            pool_id,
            &PoolConfig {
                is_permissioned,
                is_active: true,
            },
        );
        storage::write_next_pool_id(&env, pool_id + 1);
        pool_id
    }

    fn set_pool_member(env: Env, pool_id: u32, member: Address, allowed: bool) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::read_pool_config(&env, pool_id).expect("LendingPool: pool not found");
        storage::set_pool_member(&env, pool_id, &member, allowed);
    }

    fn is_pool_member(env: Env, pool_id: u32, member: Address) -> bool {
        storage::is_pool_member(&env, pool_id, &member)
    }

    fn set_pool_metadata(env: Env, pool_id: u32, metadata: PoolMetadata) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::read_pool_config(&env, pool_id).expect("LendingPool: pool not found");
        storage::write_pool_metadata(&env, pool_id, &metadata);
    }

    fn get_pool_metadata(env: Env, pool_id: u32) -> Option<PoolMetadata> {
        storage::read_pool_metadata(&env, pool_id)
    }

    fn set_pool_frozen(env: Env, pool_id: u32, frozen: bool) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::read_pool_config(&env, pool_id).expect("LendingPool: pool not found");
        let mut meta = storage::read_pool_metadata(&env, pool_id).unwrap_or(PoolMetadata {
            asset_class: 0,
            requires_kyc: false,
            is_frozen: false,
        });
        meta.is_frozen = frozen;
        storage::write_pool_metadata(&env, pool_id, &meta);
    }

    fn set_pool_asset_caps(
        env: Env,
        pool_id: u32,
        asset: Address,
        supply_cap: i128,
        borrow_cap: i128,
    ) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::read_pool_asset_config(&env, pool_id, &asset)
            .expect("LendingPool: asset not registered in pool");
        if supply_cap < 0 || borrow_cap < 0 {
            panic!("LendingPool: caps must be non-negative");
        }
        storage::write_pool_asset_caps(
            &env,
            pool_id,
            &asset,
            &AssetCaps {
                supply_cap,
                borrow_cap,
            },
        );
    }

    fn get_pool_asset_caps(env: Env, pool_id: u32, asset: Address) -> AssetCaps {
        storage::read_pool_asset_caps(&env, pool_id, &asset)
    }

    fn set_pool_liquidity_cap_bps(env: Env, pool_id: u32, asset: Address, cap_bps: u32) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::read_pool_asset_config(&env, pool_id, &asset)
            .expect("LendingPool: asset not registered in pool");
        if cap_bps > 10_000 {
            panic!("LendingPool: liquidity cap bps exceeds 100%");
        }
        storage::write_pool_liquidity_cap_bps(&env, pool_id, &asset, cap_bps);
    }

    fn get_effective_supply_cap(env: Env, pool_id: u32, asset: Address) -> i128 {
        deposit::get_effective_supply_cap(&env, pool_id, &asset)
    }

    fn deposit_backstop(
        env: Env,
        pool_id: u32,
        staker: Address,
        asset: Address,
        amount: i128,
    ) -> i128 {
        backstop::deposit_backstop(env, pool_id, staker, asset, amount)
    }

    fn withdraw_backstop(
        env: Env,
        pool_id: u32,
        staker: Address,
        asset: Address,
        shares: i128,
    ) -> i128 {
        backstop::withdraw_backstop(env, pool_id, staker, asset, shares)
    }

    fn cover_bad_debt(
        env: Env,
        pool_id: u32,
        borrower: Address,
        debt_asset: Address,
        debt_amount: i128,
    ) -> (i128, i128, i128) {
        backstop::cover_bad_debt(env, pool_id, borrower, debt_asset, debt_amount)
    }

    fn get_backstop_balance(env: Env, pool_id: u32, asset: Address) -> i128 {
        storage::read_pool_backstop_assets(&env, pool_id, &asset)
    }

    fn get_user_backstop_shares(env: Env, pool_id: u32, staker: Address, asset: Address) -> i128 {
        storage::read_pool_backstop_user_shares(&env, pool_id, &staker, &asset)
    }

    fn get_pool_reserve(env: Env, pool_id: u32, asset: Address) -> i128 {
        storage::read_pool_reserve(&env, pool_id, &asset)
    }

    fn get_pool_bad_debt(env: Env, pool_id: u32, asset: Address) -> i128 {
        storage::read_pool_bad_debt(&env, pool_id, &asset)
    }

    fn set_pool_fx_risk_config(env: Env, pool_id: u32, asset: Address, config: FxRiskConfig) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::read_pool_asset_config(&env, pool_id, &asset)
            .expect("LendingPool: asset not registered in pool");
        if config.fx_volatility_haircut_bps > 10_000 {
            panic!("LendingPool: FX haircut exceeds 100%");
        }
        storage::write_pool_fx_risk_config(&env, pool_id, &asset, &config);
    }

    fn get_pool_fx_risk_config(env: Env, pool_id: u32, asset: Address) -> Option<FxRiskConfig> {
        storage::read_pool_fx_risk_config(&env, pool_id, &asset)
    }

    fn deposit(env: Env, depositor: Address, asset: Address, amount: i128) {
        deposit::deposit_in_pool(env, DEFAULT_POOL_ID, depositor, asset, amount)
    }

    fn deposit_in_pool(env: Env, pool_id: u32, depositor: Address, asset: Address, amount: i128) {
        deposit::deposit_in_pool(env, pool_id, depositor, asset, amount)
    }

    fn borrow(env: Env, borrower: Address, asset: Address, amount: i128) {
        borrow::borrow_in_pool(env, DEFAULT_POOL_ID, borrower, asset, amount)
    }

    fn borrow_in_pool(env: Env, pool_id: u32, borrower: Address, asset: Address, amount: i128) {
        borrow::borrow_in_pool(env, pool_id, borrower, asset, amount)
    }

    fn repay(env: Env, repayer: Address, asset: Address, amount: i128) {
        repay::repay_in_pool(env, DEFAULT_POOL_ID, repayer, asset, amount)
    }

    fn repay_in_pool(env: Env, pool_id: u32, repayer: Address, asset: Address, amount: i128) {
        repay::repay_in_pool(env, pool_id, repayer, asset, amount)
    }

    fn withdraw(env: Env, withdrawer: Address, asset: Address, amount: i128) {
        withdraw::withdraw_in_pool(env, DEFAULT_POOL_ID, withdrawer, asset, amount)
    }

    fn withdraw_in_pool(env: Env, pool_id: u32, withdrawer: Address, asset: Address, amount: i128) {
        withdraw::withdraw_in_pool(env, pool_id, withdrawer, asset, amount)
    }

    fn get_health_factor(env: Env, user: Address) -> i128 {
        health::get_pool_health_factor(&env, DEFAULT_POOL_ID, &user)
    }

    fn get_pool_health_factor(env: Env, pool_id: u32, user: Address) -> i128 {
        health::get_pool_health_factor(&env, pool_id, &user)
    }

    fn get_total_collateral_usd(env: Env, user: Address) -> i128 {
        health::get_pool_total_collateral_usd(&env, DEFAULT_POOL_ID, &user)
    }

    fn get_pool_total_collateral_usd(env: Env, pool_id: u32, user: Address) -> i128 {
        health::get_pool_total_collateral_usd(&env, pool_id, &user)
    }

    fn get_total_debt_usd(env: Env, user: Address) -> i128 {
        health::get_pool_total_debt_usd(&env, DEFAULT_POOL_ID, &user)
    }

    fn get_pool_total_debt_usd(env: Env, pool_id: u32, user: Address) -> i128 {
        health::get_pool_total_debt_usd(&env, pool_id, &user)
    }

    fn get_pool_count(env: Env) -> u32 {
        storage::read_next_pool_id(&env)
    }

    fn get_pool_asset_totals(env: Env, pool_id: u32, asset: Address) -> (i128, i128) {
        match storage::read_pool_asset_state(&env, pool_id, &asset) {
            Some(state) => (state.total_deposits, state.total_borrows),
            None => (0, 0),
        }
    }

    fn add_asset(
        env: Env,
        asset: Address,
        ltoken_address: Address,
        ltv: u32,
        liquidation_threshold: u32,
        liquidation_bonus: u32,
        reserve_factor: u32,
    ) {
        Self::add_pool_asset(
            env,
            DEFAULT_POOL_ID,
            asset,
            ltoken_address,
            ltv,
            liquidation_threshold,
            liquidation_bonus,
            reserve_factor,
        );
    }

    fn add_pool_asset(
        env: Env,
        pool_id: u32,
        asset: Address,
        ltoken_address: Address,
        ltv: u32,
        liquidation_threshold: u32,
        liquidation_bonus: u32,
        reserve_factor: u32,
    ) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::read_pool_config(&env, pool_id).expect("LendingPool: pool not found");

        if storage::has_pool_asset_config(&env, pool_id, &asset) {
            panic!("LendingPool: asset already registered in pool");
        }

        let config = storage::AssetConfig {
            ltv,
            liquidation_threshold,
            liquidation_bonus,
            reserve_factor,
            ltoken_address,
            is_active: true,
        };
        storage::write_pool_asset_config(&env, pool_id, &asset, &config);

        let state = storage::AssetState {
            total_deposits: 0,
            total_borrows: 0,
            last_update_timestamp: env.ledger().timestamp(),
            borrow_index: math::SCALE,
            deposit_index: math::SCALE,
        };
        storage::write_pool_asset_state(&env, pool_id, &asset, &state);
        storage::add_to_pool_asset_list(&env, pool_id, &asset);
    }

    fn set_liquidation_engine(env: Env, engine: Address) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::write_liquidation_engine(&env, &engine);
    }

    fn propose_admin(env: Env, new_admin: Address) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        storage::write_pending_admin(&env, &new_admin);
    }

    fn accept_admin(env: Env) {
        let pending = storage::read_pending_admin(&env)
            .expect("LendingPool: no pending admin");
        pending.require_auth();
        storage::write_admin(&env, &pending);
        storage::clear_pending_admin(&env);
    }

    fn propose_oracle(env: Env, new_oracle: Address) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        let eta = env.ledger().timestamp() + 86_400;
        storage::write_pending_oracle(&env, &new_oracle, eta);
    }

    fn execute_oracle_update(env: Env) {
        let admin = storage::read_admin(&env).expect("LendingPool: not initialized");
        admin.require_auth();
        let (new_oracle, eta) = storage::read_pending_oracle(&env)
            .expect("LendingPool: no pending oracle");
        if env.ledger().timestamp() < eta {
            panic!("LendingPool: oracle timelock not elapsed");
        }
        storage::write_oracle(&env, &new_oracle);
        storage::clear_pending_oracle(&env);
    }

    fn execute_liquidation(
        env: Env,
        liquidator: Address,
        borrower: Address,
        debt_asset: Address,
        collateral_asset: Address,
        debt_amount: i128,
        collateral_amount: i128,
    ) {
        let engine = storage::read_liquidation_engine(&env)
            .expect("LendingPool: liquidation engine not set");
        engine.require_auth();
        liquidator.require_auth();

        health::execute_liquidation(
            &env,
            &liquidator,
            &borrower,
            &debt_asset,
            &collateral_asset,
            debt_amount,
            collateral_amount,
        );
    }

    fn flash_seize_collateral(
        env: Env,
        borrower: Address,
        collateral_asset: Address,
        collateral_amount: i128,
        recipient: Address,
    ) {
        let engine = storage::read_liquidation_engine(&env)
            .expect("LendingPool: liquidation engine not set");
        engine.require_auth();

        health::flash_seize_collateral(
            &env,
            &borrower,
            &collateral_asset,
            collateral_amount,
            &recipient,
        );
    }

    fn settle_liquidation_debt(
        env: Env,
        payer: Address,
        borrower: Address,
        debt_asset: Address,
        debt_amount: i128,
    ) {
        let engine = storage::read_liquidation_engine(&env)
            .expect("LendingPool: liquidation engine not set");
        engine.require_auth();

        health::settle_liquidation_debt(&env, &payer, &borrower, &debt_asset, debt_amount);
    }

    fn get_user_borrow(env: Env, user: Address, asset: Address) -> i128 {
        health::get_pool_user_borrow_actual(&env, DEFAULT_POOL_ID, &user, &asset)
    }

    fn get_asset_price(env: Env, asset: Address) -> i128 {
        health::get_price(&env, &asset)
    }

    fn get_asset_liquidation_bonus(env: Env, asset: Address) -> u32 {
        let config =
            read_pool_asset_config(&env, DEFAULT_POOL_ID, &asset).expect("Asset not registered");
        config.liquidation_bonus
    }
}
