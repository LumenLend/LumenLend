#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, Vec};

pub mod feed;

use feed::ReflectorClient;

/// Storage keys for the PriceOracle contract.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataKey {
    Admin,
    ReflectorContract,
    MaxPriceAge,
    GlobalPaused,
    AssetPaused(Address),
    AssetFeed(Address),
    SecondaryFeeds(Address),
    ManualPrice(Address),
    MaxDeviationBps(Address),
    PriceBounds(Address),
    MinLiquidity(Address),
    AssetLiquidity(Address),
}

/// Default staleness threshold: 5 minutes (300 seconds).
const DEFAULT_MAX_PRICE_AGE: u64 = 300;

/// Default max deviation across multiple oracle sources: 500 bps (5%).
const DEFAULT_MAX_DEVIATION_BPS: u32 = 500;

/// Reflector oracle prices are reported in 14-decimal fixed-point.
/// We scale them up to 18-decimal for internal use.
const REFLECTOR_SCALE_FACTOR: i128 = 10_000;

const BPS_DENOMINATOR: i128 = 10_000;

/// Hard lower/upper bounds for an asset price (18-decimal fixed-point).
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriceBounds {
    pub min_price: i128,
    pub max_price: i128,
}

/// Cached result from the oracle fetch including scaled price and raw timestamp.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriceResult {
    pub price: i128,
    pub timestamp: u64,
}

pub trait PriceOracleTrait {
    /// Initialize the oracle with a Reflector contract address.
    /// Uses default max_price_age of 300 seconds.
    fn initialize(env: Env, reflector_contract: Address);

    /// Initialize with a custom staleness threshold.
    fn initialize_with_config(env: Env, reflector_contract: Address, max_price_age: u64);

    /// Initialize with an admin, default Reflector contract, and custom staleness threshold.
    fn initialize_with_admin(
        env: Env,
        admin: Address,
        reflector_contract: Address,
        max_price_age: u64,
    );

    /// Route a specific asset (e.g. an FX/anchor stablecoin) to a dedicated Reflector feed.
    /// Admin only (fail-closed if no admin is configured).
    fn set_asset_feed(env: Env, asset: Address, feed_contract: Address);

    /// Configure secondary Reflector-compatible feeds for multi-source median aggregation.
    /// Admin only.
    fn set_secondary_feeds(env: Env, asset: Address, feeds: Vec<Address>);

    /// Set a manual fallback/circuit-breaker price (18-decimal) stamped at current ledger time.
    /// Admin only.
    fn set_manual_price(env: Env, asset: Address, price_18: i128);

    /// Clear any manual override price for an asset. Admin only.
    fn clear_manual_price(env: Env, asset: Address);

    /// Pause or unpause the global oracle circuit breaker. Admin only.
    fn set_paused(env: Env, paused: bool);

    /// Pause or unpause an individual asset's price feed circuit breaker. Admin only.
    fn set_asset_paused(env: Env, asset: Address, paused: bool);

    /// Set max allowed deviation (in basis points) across multiple fresh oracle sources.
    /// Admin only.
    fn set_max_deviation_bps(env: Env, asset: Address, max_bps: u32);

    /// Set hard min/max price bounds (18-decimal) for depeg / NAV circuit breaking.
    /// Admin only.
    fn set_price_bounds(env: Env, asset: Address, min_price: i128, max_price: i128);

    /// Set minimum required market liquidity (18-decimal USD) to protect against thin-liquidity manipulation.
    /// Admin only.
    fn set_min_liquidity(env: Env, asset: Address, min_liquidity_usd: i128);

    /// Update observed market liquidity (18-decimal USD) for an asset.
    /// Admin only.
    fn set_asset_liquidity(env: Env, asset: Address, liquidity_usd: i128);

    /// Returns the observed market liquidity (18-decimal USD) for `asset`.
    fn get_asset_liquidity(env: Env, asset: Address) -> i128;

    /// Returns the Reflector feed contract used for `asset`.
    fn get_asset_feed(env: Env, asset: Address) -> Address;

    /// Returns the aggregated USD price of an asset in 18-decimal fixed-point.
    /// Enforces pause circuit breakers, thin-liquidity thresholds, staleness checks,
    /// multi-source medianization, deviation limits, and min/max price bounds.
    fn get_price(env: Env, asset: Address) -> i128;

    /// Returns USD prices for multiple assets in a single call.
    fn get_prices(env: Env, assets: Vec<Address>) -> Vec<i128>;

    /// Returns the timestamp of the last price update from the primary feed for an asset.
    fn last_updated(env: Env, asset: Address) -> u64;
}

#[contract]
pub struct PriceOracle;

#[contractimpl]
impl PriceOracleTrait for PriceOracle {
    fn initialize(env: Env, reflector_contract: Address) {
        Self::initialize_with_config(env, reflector_contract, DEFAULT_MAX_PRICE_AGE);
    }

    fn initialize_with_config(env: Env, reflector_contract: Address, max_price_age: u64) {
        let storage = env.storage().instance();
        if storage.has(&DataKey::ReflectorContract) {
            panic!("PriceOracle: already initialized");
        }
        storage.set(&DataKey::ReflectorContract, &reflector_contract);
        storage.set(&DataKey::MaxPriceAge, &max_price_age);
    }

    fn initialize_with_admin(
        env: Env,
        admin: Address,
        reflector_contract: Address,
        max_price_age: u64,
    ) {
        Self::initialize_with_config(env.clone(), reflector_contract, max_price_age);
        env.storage().instance().set(&DataKey::Admin, &admin);
    }

    fn set_asset_feed(env: Env, asset: Address, feed_contract: Address) {
        Self::require_admin(&env);
        env.storage()
            .instance()
            .set(&DataKey::AssetFeed(asset), &feed_contract);
    }

    fn set_secondary_feeds(env: Env, asset: Address, feeds: Vec<Address>) {
        Self::require_admin(&env);
        env.storage()
            .instance()
            .set(&DataKey::SecondaryFeeds(asset), &feeds);
    }

    fn set_manual_price(env: Env, asset: Address, price_18: i128) {
        Self::require_admin(&env);
        if price_18 <= 0 {
            panic!("PriceOracle: manual price must be positive");
        }
        let result = PriceResult {
            price: price_18,
            timestamp: env.ledger().timestamp(),
        };
        env.storage()
            .instance()
            .set(&DataKey::ManualPrice(asset), &result);
    }

    fn clear_manual_price(env: Env, asset: Address) {
        Self::require_admin(&env);
        env.storage()
            .instance()
            .remove(&DataKey::ManualPrice(asset));
    }

    fn set_paused(env: Env, paused: bool) {
        Self::require_admin(&env);
        env.storage()
            .instance()
            .set(&DataKey::GlobalPaused, &paused);
    }

    fn set_asset_paused(env: Env, asset: Address, paused: bool) {
        Self::require_admin(&env);
        env.storage()
            .instance()
            .set(&DataKey::AssetPaused(asset), &paused);
    }

    fn set_max_deviation_bps(env: Env, asset: Address, max_bps: u32) {
        Self::require_admin(&env);
        env.storage()
            .instance()
            .set(&DataKey::MaxDeviationBps(asset), &max_bps);
    }

    fn set_price_bounds(env: Env, asset: Address, min_price: i128, max_price: i128) {
        Self::require_admin(&env);
        if min_price <= 0 || max_price < min_price {
            panic!("PriceOracle: invalid price bounds");
        }
        env.storage()
            .instance()
            .set(&DataKey::PriceBounds(asset), &PriceBounds { min_price, max_price });
    }

    fn set_min_liquidity(env: Env, asset: Address, min_liquidity_usd: i128) {
        Self::require_admin(&env);
        if min_liquidity_usd < 0 {
            panic!("PriceOracle: min liquidity must be non-negative");
        }
        env.storage()
            .instance()
            .set(&DataKey::MinLiquidity(asset), &min_liquidity_usd);
    }

    fn set_asset_liquidity(env: Env, asset: Address, liquidity_usd: i128) {
        Self::require_admin(&env);
        if liquidity_usd < 0 {
            panic!("PriceOracle: liquidity must be non-negative");
        }
        env.storage()
            .instance()
            .set(&DataKey::AssetLiquidity(asset), &liquidity_usd);
    }

    fn get_asset_liquidity(env: Env, asset: Address) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::AssetLiquidity(asset))
            .unwrap_or(0)
    }

    fn get_asset_feed(env: Env, asset: Address) -> Address {
        let storage = env.storage().instance();
        storage
            .get(&DataKey::AssetFeed(asset))
            .unwrap_or_else(|| {
                storage
                    .get(&DataKey::ReflectorContract)
                    .expect("PriceOracle: not initialized")
            })
    }

    fn get_price(env: Env, asset: Address) -> i128 {
        Self::check_circuit_breakers(&env, &asset);

        let max_price_age: u64 = env
            .storage()
            .instance()
            .get(&DataKey::MaxPriceAge)
            .unwrap_or(DEFAULT_MAX_PRICE_AGE);
        let now = env.ledger().timestamp();

        let mut prices: Vec<i128> = Vec::new(&env);

        // 1. Primary Reflector feed.
        let primary_feed = Self::get_asset_feed(env.clone(), asset.clone());
        if let Some(p) = Self::try_fetch_feed_price(&env, &primary_feed, &asset, now, max_price_age)
        {
            prices.push_back(p);
        }

        // 2. Optional secondary feeds for multi-source aggregation.
        if let Some(secondary) = env
            .storage()
            .instance()
            .get::<_, Vec<Address>>(&DataKey::SecondaryFeeds(asset.clone()))
        {
            for feed_addr in secondary.iter() {
                if let Some(p) =
                    Self::try_fetch_feed_price(&env, &feed_addr, &asset, now, max_price_age)
                {
                    prices.push_back(p);
                }
            }
        }

        // 3. Optional manual fallback / CEX-relayed price (subject to staleness).
        if let Some(manual) = env
            .storage()
            .instance()
            .get::<_, PriceResult>(&DataKey::ManualPrice(asset.clone()))
        {
            let is_fresh = now <= manual.timestamp || (now - manual.timestamp) <= max_price_age;
            if is_fresh && manual.price > 0 {
                prices.push_back(manual.price);
            }
        }

        if prices.is_empty() {
            panic!("PriceOracle: stale price");
        }

        let sorted = Self::sort_prices(&prices);
        let len = sorted.len();
        let median = if len % 2 == 1 {
            sorted.get(len / 2).unwrap()
        } else {
            let a = sorted.get((len / 2) - 1).unwrap();
            let b = sorted.get(len / 2).unwrap();
            a.checked_add(b).expect("PriceOracle: median overflow") / 2
        };

        // Enforce cross-source deviation limit when 2+ sources report fresh prices.
        if len >= 2 {
            let min_p = sorted.get(0).unwrap();
            let max_p = sorted.get(len - 1).unwrap();
            let max_dev_bps: u32 = env
                .storage()
                .instance()
                .get(&DataKey::MaxDeviationBps(asset.clone()))
                .unwrap_or(DEFAULT_MAX_DEVIATION_BPS);
            let spread = max_p.checked_sub(min_p).expect("PriceOracle: spread overflow");
            let dev_bps = spread
                .checked_mul(BPS_DENOMINATOR)
                .expect("PriceOracle: deviation overflow")
                / median;
            if dev_bps > max_dev_bps as i128 {
                panic!("PriceOracle: price deviation exceeds limit");
            }
        }

        // Enforce hard price bounds (stablecoin depeg / RWA NAV guard).
        if let Some(bounds) = env
            .storage()
            .instance()
            .get::<_, PriceBounds>(&DataKey::PriceBounds(asset))
        {
            if median < bounds.min_price || median > bounds.max_price {
                panic!("PriceOracle: price out of bounds");
            }
        }

        median
    }

    fn get_prices(env: Env, assets: Vec<Address>) -> Vec<i128> {
        let mut prices = Vec::new(&env);
        for asset in assets.iter() {
            prices.push_back(Self::get_price(env.clone(), asset));
        }
        prices
    }

    fn last_updated(env: Env, asset: Address) -> u64 {
        let reflector_address = Self::get_asset_feed(env.clone(), asset.clone());
        let reflector = ReflectorClient::new(&env, &reflector_address);
        let result = reflector.last_price(&asset);
        result.timestamp
    }
}

impl PriceOracle {
    /// Fail-closed admin check. Panics if no admin was set during initialization.
    fn require_admin(env: &Env) {
        let storage = env.storage().instance();
        if !storage.has(&DataKey::ReflectorContract) {
            panic!("PriceOracle: not initialized");
        }
        let admin: Address = storage
            .get(&DataKey::Admin)
            .expect("PriceOracle: admin not set");
        admin.require_auth();
    }

    fn check_circuit_breakers(env: &Env, asset: &Address) {
        let storage = env.storage().instance();
        if storage.get::<_, bool>(&DataKey::GlobalPaused).unwrap_or(false) {
            panic!("PriceOracle: oracle paused");
        }
        if storage
            .get::<_, bool>(&DataKey::AssetPaused(asset.clone()))
            .unwrap_or(false)
        {
            panic!("PriceOracle: asset feed paused");
        }

        let min_liq: i128 = storage
            .get(&DataKey::MinLiquidity(asset.clone()))
            .unwrap_or(0);
        if min_liq > 0 {
            let current_liq: i128 = storage
                .get(&DataKey::AssetLiquidity(asset.clone()))
                .unwrap_or(0);
            if current_liq < min_liq {
                panic!("PriceOracle: insufficient market liquidity");
            }
        }
    }

    fn try_fetch_feed_price(
        env: &Env,
        feed_address: &Address,
        asset: &Address,
        now: u64,
        max_price_age: u64,
    ) -> Option<i128> {
        let reflector = ReflectorClient::new(env, feed_address);
        let result = reflector.last_price(asset);
        if result.price <= 0 {
            return None;
        }
        if now > result.timestamp && (now - result.timestamp) > max_price_age {
            return None;
        }
        let price_18 = result
            .price
            .checked_mul(REFLECTOR_SCALE_FACTOR)
            .expect("PriceOracle: price overflow during scaling");
        Some(price_18)
    }

    fn sort_prices(input: &Vec<i128>) -> Vec<i128> {
        let mut out = input.clone();
        let n = out.len();
        for i in 1..n {
            let key = out.get(i).unwrap();
            let mut j = i;
            while j > 0 && out.get(j - 1).unwrap() > key {
                out.set(j, out.get(j - 1).unwrap());
                j -= 1;
            }
            out.set(j, key);
        }
        out
    }
}
