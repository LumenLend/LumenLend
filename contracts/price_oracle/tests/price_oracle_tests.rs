use price_oracle::{PriceOracle, PriceOracleClient, feed::ReflectorPriceResponse};
use soroban_sdk::{testutils::Address as TestAddress, Address, contracttype, Env, testutils::Ledger};

/// A mock Reflector oracle that emulates `lastprice`.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
enum MockReflectorKey {
    Price,
    Timestamp,
}

#[soroban_sdk::contract]
pub struct MockReflector;

#[soroban_sdk::contractimpl]
impl MockReflector {
    pub fn set_last_price(env: Env, price: i128, timestamp: u64) {
        env.storage().instance().set(&MockReflectorKey::Price, &price);
        env.storage().instance().set(&MockReflectorKey::Timestamp, &timestamp);
    }

    pub fn lastprice(env: Env, _asset: Address) -> ReflectorPriceResponse {
        let price = env.storage().instance().get::<_, i128>(&MockReflectorKey::Price).unwrap_or(0);
        let timestamp = env.storage().instance().get::<_, u64>(&MockReflectorKey::Timestamp).unwrap_or(0);
        ReflectorPriceResponse { price, timestamp }
    }
}

fn setup(env: &Env) -> (PriceOracleClient<'_>, Address) {
    let reflector = env.register_contract(None, MockReflector);
    let oracle = PriceOracleClient::new(env, &env.register_contract(None, PriceOracle));
    oracle.initialize(&reflector);
    (oracle, reflector)
}

#[test]
#[should_panic]
fn test_double_initialize_panics() {
    let env = Env::default();
    let reflector = env.register_contract(None, MockReflector);
    let oracle = PriceOracleClient::new(&env, &env.register_contract(None, PriceOracle));
    oracle.initialize(&reflector);
    oracle.initialize(&reflector);
}

#[test]
#[should_panic]
fn test_stale_price_panics() {
    let env = Env::default();
    let (oracle, reflector) = setup(&env);

    let mock = MockReflectorClient::new(&env, &reflector);
    let asset = Address::generate(&env);
    // Report a price with an old timestamp, then advance the ledger well past
    // the staleness window (default max_price_age = 300s).
    mock.set_last_price(&1_000_000_000_000_00i128, &1_000);
    env.ledger().set_timestamp(1_000 + 301);

    let _ = oracle.get_price(&asset);
}

#[test]
fn test_get_price_scales_14_to_18_decimal() {
    let env = Env::default();
    let (oracle, reflector) = setup(&env);

    let mock = MockReflectorClient::new(&env, &reflector);
    let asset = Address::generate(&env);
    // Reflector reports price in 14-decimal fixed point. 1.0 USD = 1e14.
    mock.set_last_price(&1_000_000_000_000_00i128, &env.ledger().timestamp());

    let price = oracle.get_price(&asset);
    // Scale by 1e4: 1e14 * 1e4 = 1e18.
    assert_eq!(price, 1_000_000_000_000_000_000i128);
}

#[test]
fn test_get_prices_batch() {
    let env = Env::default();
    let (oracle, reflector) = setup(&env);

    let mock = MockReflectorClient::new(&env, &reflector);
    mock.set_last_price(&2_000_000_000_000_00i128, &env.ledger().timestamp());

    let a1 = Address::generate(&env);
    let a2 = Address::generate(&env);
    let mut assets = soroban_sdk::Vec::new(&env);
    assets.push_back(a1);
    assets.push_back(a2);

    let prices = oracle.get_prices(&assets);
    assert_eq!(prices.len(), 2);
    assert_eq!(prices.get(0).unwrap(), 2_000_000_000_000_000_000i128);
    assert_eq!(prices.get(1).unwrap(), 2_000_000_000_000_000_000i128);
}

#[test]
fn test_per_asset_fx_feed_routing() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let crypto_feed = env.register_contract(None, MockReflector);
    let fx_feed = env.register_contract(None, MockReflector);

    let oracle = PriceOracleClient::new(&env, &env.register_contract(None, PriceOracle));
    oracle.initialize_with_admin(&admin, &crypto_feed, &300);

    let xlm = Address::generate(&env);
    let eurc = Address::generate(&env);

    env.mock_all_auths();
    oracle.set_asset_feed(&eurc, &fx_feed);

    let now = env.ledger().timestamp();
    // Crypto feed: XLM = $0.25 (0.25 * 1e14)
    MockReflectorClient::new(&env, &crypto_feed).set_last_price(&25_000_000_000_000i128, &now);
    // FX feed: EURC = $1.08 (1.08 * 1e14)
    MockReflectorClient::new(&env, &fx_feed).set_last_price(&108_000_000_000_000i128, &now);

    assert_eq!(oracle.get_price(&xlm), 250_000_000_000_000_000i128);
    assert_eq!(oracle.get_price(&eurc), 1_080_000_000_000_000_000i128);
}

#[test]
#[should_panic(expected = "admin not set")]
fn test_set_asset_feed_without_admin_panics() {
    let env = Env::default();
    let (oracle, _reflector) = setup(&env);
    let asset = Address::generate(&env);
    let feed = env.register_contract(None, MockReflector);
    env.mock_all_auths();
    oracle.set_asset_feed(&asset, &feed);
}

#[test]
fn test_multi_source_median_aggregation() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let f1 = env.register_contract(None, MockReflector);
    let f2 = env.register_contract(None, MockReflector);
    let f3 = env.register_contract(None, MockReflector);

    let oracle = PriceOracleClient::new(&env, &env.register_contract(None, PriceOracle));
    oracle.initialize_with_admin(&admin, &f1, &300);

    let asset = Address::generate(&env);
    let now = env.ledger().timestamp();
    MockReflectorClient::new(&env, &f1).set_last_price(&100_000_000_000_000i128, &now); // $1.00
    MockReflectorClient::new(&env, &f2).set_last_price(&102_000_000_000_000i128, &now); // $1.02
    MockReflectorClient::new(&env, &f3).set_last_price(&101_000_000_000_000i128, &now); // $1.01

    let mut secondary = soroban_sdk::Vec::new(&env);
    secondary.push_back(f2);
    secondary.push_back(f3);

    env.mock_all_auths();
    oracle.set_secondary_feeds(&asset, &secondary);

    // Median of [$1.00, $1.01, $1.02] = $1.01
    assert_eq!(oracle.get_price(&asset), 1_010_000_000_000_000_000i128);
}

#[test]
#[should_panic(expected = "deviation exceeds limit")]
fn test_deviation_limit_circuit_breaker() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let f1 = env.register_contract(None, MockReflector);
    let f2 = env.register_contract(None, MockReflector);

    let oracle = PriceOracleClient::new(&env, &env.register_contract(None, PriceOracle));
    oracle.initialize_with_admin(&admin, &f1, &300);

    let asset = Address::generate(&env);
    let now = env.ledger().timestamp();
    MockReflectorClient::new(&env, &f1).set_last_price(&100_000_000_000_000i128, &now); // $1.00
    MockReflectorClient::new(&env, &f2).set_last_price(&150_000_000_000_000i128, &now); // $1.50

    let mut secondary = soroban_sdk::Vec::new(&env);
    secondary.push_back(f2);

    env.mock_all_auths();
    oracle.set_secondary_feeds(&asset, &secondary);
    let _ = oracle.get_price(&asset);
}

#[test]
#[should_panic(expected = "insufficient market liquidity")]
fn test_thin_liquidity_guard_panics() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let f1 = env.register_contract(None, MockReflector);
    let oracle = PriceOracleClient::new(&env, &env.register_contract(None, PriceOracle));
    oracle.initialize_with_admin(&admin, &f1, &300);

    let asset = Address::generate(&env);
    MockReflectorClient::new(&env, &f1)
        .set_last_price(&100_000_000_000_000i128, &env.ledger().timestamp());

    env.mock_all_auths();
    oracle.set_min_liquidity(&asset, &500_000_000_000_000_000_000_000i128);
    oracle.set_asset_liquidity(&asset, &100_000_000_000_000_000_000_000i128);

    let _ = oracle.get_price(&asset);
}

#[test]
#[should_panic(expected = "oracle paused")]
fn test_global_pause_circuit_breaker() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let f1 = env.register_contract(None, MockReflector);
    let oracle = PriceOracleClient::new(&env, &env.register_contract(None, PriceOracle));
    oracle.initialize_with_admin(&admin, &f1, &300);

    let asset = Address::generate(&env);
    MockReflectorClient::new(&env, &f1)
        .set_last_price(&100_000_000_000_000i128, &env.ledger().timestamp());

    env.mock_all_auths();
    oracle.set_paused(&true);
    let _ = oracle.get_price(&asset);
}

#[test]
#[should_panic(expected = "out of bounds")]
fn test_price_bounds_depeg_guard() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let f1 = env.register_contract(None, MockReflector);
    let oracle = PriceOracleClient::new(&env, &env.register_contract(None, PriceOracle));
    oracle.initialize_with_admin(&admin, &f1, &300);

    let usdc = Address::generate(&env);
    MockReflectorClient::new(&env, &f1)
        .set_last_price(&80_000_000_000_000i128, &env.ledger().timestamp()); // $0.80 depeg

    env.mock_all_auths();
    oracle.set_price_bounds(
        &usdc,
        &950_000_000_000_000_000i128,
        &1_050_000_000_000_000_000i128,
    );
    let _ = oracle.get_price(&usdc);
}