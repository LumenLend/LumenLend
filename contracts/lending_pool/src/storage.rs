use soroban_sdk::{contracttype, Address, Env, Vec};

pub const DEFAULT_POOL_ID: u32 = 0;

/// Per-user position snapshot.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserPosition {
    pub deposits: soroban_sdk::Map<Address, i128>,
    pub borrows: soroban_sdk::Map<Address, i128>,
}

/// Configuration for an isolated lending pool.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolConfig {
    pub is_permissioned: bool,
    pub is_active: bool,
}

/// Compliance and asset-class metadata for a lending pool.
/// `asset_class`: 0 = Crypto, 1 = FX / Stablecoin, 2 = RWA / Tokenized Treasury.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolMetadata {
    pub asset_class: u32,
    pub requires_kyc: bool,
    pub is_frozen: bool,
}

/// Per-asset supply and borrow caps within a pool (0 = unlimited).
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetCaps {
    pub supply_cap: i128,
    pub borrow_cap: i128,
}

/// Anchor-specific FX / RWA risk parameters applied to collateral in a pool.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxRiskConfig {
    pub issuer_anchor: Address,
    pub currency_code: soroban_sdk::Symbol,
    pub fx_volatility_haircut_bps: u32,
    pub settlement_window_secs: u64,
}

/// Risk parameters configured per supported asset within a pool.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetConfig {
    pub ltv: u32,
    pub liquidation_threshold: u32,
    pub liquidation_bonus: u32,
    pub reserve_factor: u32,
    pub ltoken_address: Address,
    pub is_active: bool,
}

/// Accrual / liquidity state tracked per supported asset within a pool.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetState {
    pub total_deposits: i128,
    pub total_borrows: i128,
    pub last_update_timestamp: u64,
    pub borrow_index: i128,
    pub deposit_index: i128,
}

/// All storage keys for the LendingPool contract.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataKey {
    Admin,
    PendingAdmin,
    Oracle,
    PendingOracle,
    InterestRateModel,
    LiquidationEngine,
    NextPoolId,
    PoolConfig(u32),
    PoolMetadata(u32),
    PoolMember(u32, Address),
    PoolAssetConfig(u32, Address),
    PoolAssetCaps(u32, Address),
    PoolLiquidityCapBps(u32, Address),
    PoolFxRiskConfig(u32, Address),
    PoolReserve(u32, Address),
    PoolBackstopAssets(u32, Address),
    PoolBackstopTotalShares(u32, Address),
    PoolBackstopUserShares(u32, Address, Address),
    PoolBadDebt(u32, Address),
    PoolAssetState(u32, Address),
    PoolUserDeposit(u32, Address, Address),
    PoolUserBorrow(u32, Address, Address),
    PoolAssetList(u32),
}

// ---------------------------------------------------------------------------
// PoolConfig & Allowlist helpers
// ---------------------------------------------------------------------------

pub fn read_next_pool_id(env: &Env) -> u32 {
    env.storage().instance().get(&DataKey::NextPoolId).unwrap_or(1)
}

pub fn write_next_pool_id(env: &Env, next_id: u32) {
    env.storage().instance().set(&DataKey::NextPoolId, &next_id);
}

pub fn read_pool_config(env: &Env, pool_id: u32) -> Option<PoolConfig> {
    env.storage().instance().get(&DataKey::PoolConfig(pool_id))
}

pub fn write_pool_config(env: &Env, pool_id: u32, config: &PoolConfig) {
    env.storage()
        .instance()
        .set(&DataKey::PoolConfig(pool_id), config);
}

pub fn is_pool_member(env: &Env, pool_id: u32, member: &Address) -> bool {
    env.storage()
        .instance()
        .get(&DataKey::PoolMember(pool_id, member.clone()))
        .unwrap_or(false)
}

pub fn set_pool_member(env: &Env, pool_id: u32, member: &Address, allowed: bool) {
    env.storage()
        .instance()
        .set(&DataKey::PoolMember(pool_id, member.clone()), &allowed);
}

pub fn require_pool_access(env: &Env, pool_id: u32, user: &Address) {
    let pool = read_pool_config(env, pool_id).unwrap_or_else(|| {
        if pool_id == DEFAULT_POOL_ID {
            PoolConfig {
                is_permissioned: false,
                is_active: true,
            }
        } else {
            panic!("LendingPool: pool not found");
        }
    });
    if !pool.is_active {
        panic!("LendingPool: pool is not active");
    }
    if let Some(meta) = read_pool_metadata(env, pool_id) {
        if meta.is_frozen {
            panic!("LendingPool: pool is frozen");
        }
    }
    if pool.is_permissioned && !is_pool_member(env, pool_id, user) {
        panic!("LendingPool: address not allowlisted for permissioned pool");
    }
}

pub fn read_pool_metadata(env: &Env, pool_id: u32) -> Option<PoolMetadata> {
    env.storage().instance().get(&DataKey::PoolMetadata(pool_id))
}

pub fn write_pool_metadata(env: &Env, pool_id: u32, meta: &PoolMetadata) {
    env.storage()
        .instance()
        .set(&DataKey::PoolMetadata(pool_id), meta);
}

pub fn read_pool_asset_caps(env: &Env, pool_id: u32, asset: &Address) -> AssetCaps {
    env.storage()
        .instance()
        .get(&DataKey::PoolAssetCaps(pool_id, asset.clone()))
        .unwrap_or(AssetCaps {
            supply_cap: 0,
            borrow_cap: 0,
        })
}

pub fn write_pool_asset_caps(env: &Env, pool_id: u32, asset: &Address, caps: &AssetCaps) {
    env.storage()
        .instance()
        .set(&DataKey::PoolAssetCaps(pool_id, asset.clone()), caps);
}

pub fn read_pool_fx_risk_config(
    env: &Env,
    pool_id: u32,
    asset: &Address,
) -> Option<FxRiskConfig> {
    env.storage()
        .instance()
        .get(&DataKey::PoolFxRiskConfig(pool_id, asset.clone()))
}

pub fn write_pool_fx_risk_config(
    env: &Env,
    pool_id: u32,
    asset: &Address,
    config: &FxRiskConfig,
) {
    env.storage()
        .instance()
        .set(&DataKey::PoolFxRiskConfig(pool_id, asset.clone()), config);
}

// ---------------------------------------------------------------------------
// Liquidity-fed cap, reserve, backstop & bad-debt helpers
// ---------------------------------------------------------------------------

pub fn read_pool_liquidity_cap_bps(env: &Env, pool_id: u32, asset: &Address) -> u32 {
    env.storage()
        .instance()
        .get(&DataKey::PoolLiquidityCapBps(pool_id, asset.clone()))
        .unwrap_or(0)
}

pub fn write_pool_liquidity_cap_bps(env: &Env, pool_id: u32, asset: &Address, cap_bps: u32) {
    env.storage()
        .instance()
        .set(&DataKey::PoolLiquidityCapBps(pool_id, asset.clone()), &cap_bps);
}

pub fn read_pool_reserve(env: &Env, pool_id: u32, asset: &Address) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::PoolReserve(pool_id, asset.clone()))
        .unwrap_or(0)
}

pub fn write_pool_reserve(env: &Env, pool_id: u32, asset: &Address, amount: i128) {
    env.storage()
        .instance()
        .set(&DataKey::PoolReserve(pool_id, asset.clone()), &amount);
}

pub fn read_pool_backstop_assets(env: &Env, pool_id: u32, asset: &Address) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::PoolBackstopAssets(pool_id, asset.clone()))
        .unwrap_or(0)
}

pub fn write_pool_backstop_assets(env: &Env, pool_id: u32, asset: &Address, amount: i128) {
    env.storage()
        .instance()
        .set(&DataKey::PoolBackstopAssets(pool_id, asset.clone()), &amount);
}

pub fn read_pool_backstop_total_shares(env: &Env, pool_id: u32, asset: &Address) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::PoolBackstopTotalShares(pool_id, asset.clone()))
        .unwrap_or(0)
}

pub fn write_pool_backstop_total_shares(env: &Env, pool_id: u32, asset: &Address, shares: i128) {
    env.storage()
        .instance()
        .set(&DataKey::PoolBackstopTotalShares(pool_id, asset.clone()), &shares);
}

const PERSISTENT_BUMP_AMOUNT: u32 = 518_400; // ~30 days
const PERSISTENT_LIFETIME_THRESHOLD: u32 = 259_200; // ~15 days

pub fn read_pool_backstop_user_shares(
    env: &Env,
    pool_id: u32,
    user: &Address,
    asset: &Address,
) -> i128 {
    let persistent = env.storage().persistent();
    let key = DataKey::PoolBackstopUserShares(pool_id, user.clone(), asset.clone());
    let shares = persistent.get(&key).unwrap_or(0);
    if shares > 0 {
        persistent.extend_ttl(&key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
    }
    shares
}

pub fn write_pool_backstop_user_shares(
    env: &Env,
    pool_id: u32,
    user: &Address,
    asset: &Address,
    shares: i128,
) {
    let persistent = env.storage().persistent();
    let key = DataKey::PoolBackstopUserShares(pool_id, user.clone(), asset.clone());
    if shares == 0 {
        persistent.remove(&key);
    } else {
        persistent.set(&key, &shares);
        persistent.extend_ttl(&key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
    }
}

pub fn read_pool_bad_debt(env: &Env, pool_id: u32, asset: &Address) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::PoolBadDebt(pool_id, asset.clone()))
        .unwrap_or(0)
}

pub fn write_pool_bad_debt(env: &Env, pool_id: u32, asset: &Address, amount: i128) {
    env.storage()
        .instance()
        .set(&DataKey::PoolBadDebt(pool_id, asset.clone()), &amount);
}

// ---------------------------------------------------------------------------
// Pool-scoped AssetConfig helpers
// ---------------------------------------------------------------------------

pub fn read_pool_asset_config(env: &Env, pool_id: u32, asset: &Address) -> Option<AssetConfig> {
    env.storage()
        .instance()
        .get(&DataKey::PoolAssetConfig(pool_id, asset.clone()))
}

pub fn write_pool_asset_config(env: &Env, pool_id: u32, asset: &Address, config: &AssetConfig) {
    env.storage()
        .instance()
        .set(&DataKey::PoolAssetConfig(pool_id, asset.clone()), config);
}

pub fn has_pool_asset_config(env: &Env, pool_id: u32, asset: &Address) -> bool {
    env.storage()
        .instance()
        .has(&DataKey::PoolAssetConfig(pool_id, asset.clone()))
}

pub fn read_asset_config(env: &Env, asset: &Address) -> Option<AssetConfig> {
    read_pool_asset_config(env, DEFAULT_POOL_ID, asset)
}

pub fn write_asset_config(env: &Env, asset: &Address, config: &AssetConfig) {
    write_pool_asset_config(env, DEFAULT_POOL_ID, asset, config)
}

pub fn has_asset_config(env: &Env, asset: &Address) -> bool {
    has_pool_asset_config(env, DEFAULT_POOL_ID, asset)
}

// ---------------------------------------------------------------------------
// Pool-scoped AssetState helpers
// ---------------------------------------------------------------------------

pub fn read_pool_asset_state(env: &Env, pool_id: u32, asset: &Address) -> Option<AssetState> {
    env.storage()
        .instance()
        .get(&DataKey::PoolAssetState(pool_id, asset.clone()))
}

pub fn write_pool_asset_state(env: &Env, pool_id: u32, asset: &Address, state: &AssetState) {
    env.storage()
        .instance()
        .set(&DataKey::PoolAssetState(pool_id, asset.clone()), state);
}

pub fn read_asset_state(env: &Env, asset: &Address) -> Option<AssetState> {
    read_pool_asset_state(env, DEFAULT_POOL_ID, asset)
}

pub fn write_asset_state(env: &Env, asset: &Address, state: &AssetState) {
    write_pool_asset_state(env, DEFAULT_POOL_ID, asset, state)
}

// ---------------------------------------------------------------------------
// Pool-scoped UserPosition helpers
// ---------------------------------------------------------------------------

pub fn get_pool_user_deposit(env: &Env, pool_id: u32, user: &Address, asset: &Address) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::PoolUserDeposit(pool_id, user.clone(), asset.clone()))
        .unwrap_or(0)
}

pub fn set_pool_user_deposit(
    env: &Env,
    pool_id: u32,
    user: &Address,
    asset: &Address,
    amount: i128,
) {
    env.storage()
        .instance()
        .set(&DataKey::PoolUserDeposit(pool_id, user.clone(), asset.clone()), &amount);
}

pub fn get_pool_user_borrow(env: &Env, pool_id: u32, user: &Address, asset: &Address) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::PoolUserBorrow(pool_id, user.clone(), asset.clone()))
        .unwrap_or(0)
}

pub fn set_pool_user_borrow(
    env: &Env,
    pool_id: u32,
    user: &Address,
    asset: &Address,
    amount: i128,
) {
    env.storage()
        .instance()
        .set(&DataKey::PoolUserBorrow(pool_id, user.clone(), asset.clone()), &amount);
}

pub fn get_user_deposit(env: &Env, user: &Address, asset: &Address) -> i128 {
    get_pool_user_deposit(env, DEFAULT_POOL_ID, user, asset)
}

pub fn set_user_deposit(env: &Env, user: &Address, asset: &Address, amount: i128) {
    set_pool_user_deposit(env, DEFAULT_POOL_ID, user, asset, amount)
}

pub fn get_user_borrow(env: &Env, user: &Address, asset: &Address) -> i128 {
    get_pool_user_borrow(env, DEFAULT_POOL_ID, user, asset)
}

pub fn set_user_borrow(env: &Env, user: &Address, asset: &Address, amount: i128) {
    set_pool_user_borrow(env, DEFAULT_POOL_ID, user, asset, amount)
}

// ---------------------------------------------------------------------------
// Admin / oracle / interest rate model helpers
// ---------------------------------------------------------------------------

pub fn read_admin(env: &Env) -> Option<Address> {
    env.storage().instance().get(&DataKey::Admin)
}

pub fn write_admin(env: &Env, admin: &Address) {
    env.storage().instance().set(&DataKey::Admin, admin);
}

pub fn read_oracle(env: &Env) -> Option<Address> {
    env.storage().instance().get(&DataKey::Oracle)
}

pub fn write_oracle(env: &Env, oracle: &Address) {
    env.storage().instance().set(&DataKey::Oracle, oracle);
}

pub fn read_pending_admin(env: &Env) -> Option<Address> {
    env.storage().instance().get(&DataKey::PendingAdmin)
}

pub fn write_pending_admin(env: &Env, admin: &Address) {
    env.storage().instance().set(&DataKey::PendingAdmin, admin);
}

pub fn clear_pending_admin(env: &Env) {
    env.storage().instance().remove(&DataKey::PendingAdmin);
}

pub fn read_pending_oracle(env: &Env) -> Option<(Address, u64)> {
    env.storage().instance().get(&DataKey::PendingOracle)
}

pub fn write_pending_oracle(env: &Env, oracle: &Address, eta: u64) {
    env.storage()
        .instance()
        .set(&DataKey::PendingOracle, &(oracle.clone(), eta));
}

pub fn clear_pending_oracle(env: &Env) {
    env.storage().instance().remove(&DataKey::PendingOracle);
}

pub fn read_interest_rate_model(env: &Env) -> Option<Address> {
    env.storage().instance().get(&DataKey::InterestRateModel)
}

pub fn write_interest_rate_model(env: &Env, irm: &Address) {
    env.storage()
        .instance()
        .set(&DataKey::InterestRateModel, irm);
}

pub fn read_liquidation_engine(env: &Env) -> Option<Address> {
    env.storage().instance().get(&DataKey::LiquidationEngine)
}

pub fn write_liquidation_engine(env: &Env, engine: &Address) {
    env.storage().instance().set(&DataKey::LiquidationEngine, engine);
}

// ---------------------------------------------------------------------------
// Pool-scoped AssetList helpers
// ---------------------------------------------------------------------------

pub fn get_pool_asset_list(env: &Env, pool_id: u32) -> Option<Vec<Address>> {
    env.storage()
        .instance()
        .get(&DataKey::PoolAssetList(pool_id))
}

pub fn add_to_pool_asset_list(env: &Env, pool_id: u32, asset: &Address) {
    let mut list: Vec<Address> = get_pool_asset_list(env, pool_id).unwrap_or_else(|| Vec::new(env));
    list.push_back(asset.clone());
    env.storage()
        .instance()
        .set(&DataKey::PoolAssetList(pool_id), &list);
}

pub fn get_asset_list(env: &Env) -> Option<Vec<Address>> {
    get_pool_asset_list(env, DEFAULT_POOL_ID)
}

pub fn add_to_asset_list(env: &Env, asset: &Address) {
    add_to_pool_asset_list(env, DEFAULT_POOL_ID, asset)
}
