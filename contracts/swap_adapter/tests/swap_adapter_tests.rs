use soroban_sdk::{
    contract, contractimpl, contracttype, testutils::Address as TestAddress, Address, Env, IntoVal,
    Symbol, Val, Vec,
};
use swap_adapter::{SwapAdapter, SwapAdapterClient};

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
enum MockTokenKey {
    Balance(Address),
}

#[contract]
pub struct MockToken;

#[contractimpl]
impl MockToken {
    pub fn mint(env: Env, to: Address, amount: i128) {
        let bal = env
            .storage()
            .instance()
            .get::<_, i128>(&MockTokenKey::Balance(to.clone()))
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&MockTokenKey::Balance(to), &(bal + amount));
    }

    pub fn approve(_env: Env, _from: Address, _spender: Address, _amount: i128, _exp: u32) {}

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        let fb = env
            .storage()
            .instance()
            .get::<_, i128>(&MockTokenKey::Balance(from.clone()))
            .unwrap_or(0);
        assert!(fb >= amount, "MockToken: insufficient balance");
        env.storage()
            .instance()
            .set(&MockTokenKey::Balance(from), &(fb - amount));
        let tb = env
            .storage()
            .instance()
            .get::<_, i128>(&MockTokenKey::Balance(to.clone()))
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&MockTokenKey::Balance(to), &(tb + amount));
    }

    pub fn transfer_from(env: Env, _spender: Address, from: Address, to: Address, amount: i128) {
        Self::transfer(env, from, to, amount);
    }

    pub fn balance(env: Env, owner: Address) -> i128 {
        env.storage()
            .instance()
            .get::<_, i128>(&MockTokenKey::Balance(owner))
            .unwrap_or(0)
    }
}

#[contract]
pub struct MockSoroswapRouter;

#[contractimpl]
impl MockSoroswapRouter {
    /// Emulates Soroswap Router's `swap_exact_tokens_for_tokens` at a 1:2 rate.
    pub fn swap_exact_tokens_for_tokens(
        env: Env,
        amount_in: i128,
        amount_out_min: i128,
        path: Vec<Address>,
        to: Address,
        _deadline: u64,
    ) -> Vec<i128> {
        let token_in = path.get(0).unwrap();
        let token_out = path.get(1).unwrap();

        let amount_out = amount_in * 2;
        assert!(amount_out >= amount_out_min, "Router: slippage");

        let out_args: Vec<Val> = (env.current_contract_address(), to, amount_out).into_val(&env);
        env.invoke_contract::<()>(&token_out, &Symbol::new(&env, "transfer"), out_args);

        let _ = token_in;
        let mut amounts = Vec::new(&env);
        amounts.push_back(amount_in);
        amounts.push_back(amount_out);
        amounts
    }
}

#[test]
fn test_swap_adapter_routes_through_dex_router() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    let token_in = env.register_contract(None, MockToken);
    let token_out = env.register_contract(None, MockToken);
    let router = env.register_contract(None, MockSoroswapRouter);

    let adapter_id = env.register_contract(None, SwapAdapter);
    let adapter = SwapAdapterClient::new(&env, &adapter_id);
    adapter.initialize(&admin, &router);
    assert_eq!(adapter.get_router(), router);

    MockTokenClient::new(&env, &token_in).mint(&user, &500);
    MockTokenClient::new(&env, &token_out).mint(&router, &2000);

    let out = adapter.swap(&user, &token_in, &token_out, &500, &900);
    assert_eq!(out, 1000);
    assert_eq!(MockTokenClient::new(&env, &token_out).balance(&user), 1000);
}

#[test]
#[should_panic(expected = "slippage")]
fn test_swap_adapter_enforces_min_amount_out() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    let token_in = env.register_contract(None, MockToken);
    let token_out = env.register_contract(None, MockToken);
    let router = env.register_contract(None, MockSoroswapRouter);

    let adapter_id = env.register_contract(None, SwapAdapter);
    let adapter = SwapAdapterClient::new(&env, &adapter_id);
    adapter.initialize(&admin, &router);

    MockTokenClient::new(&env, &token_in).mint(&user, &500);
    MockTokenClient::new(&env, &token_out).mint(&router, &2000);

    // 500 * 2 = 1000 < 1200 -> must panic.
    let _ = adapter.swap(&user, &token_in, &token_out, &500, &1200);
}

#[test]
fn test_swap_adapter_multi_hop_path() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    let ustry = env.register_contract(None, MockToken);
    let usdc = env.register_contract(None, MockToken);
    let eurc = env.register_contract(None, MockToken);
    let router = env.register_contract(None, MockSoroswapRouter);

    let adapter_id = env.register_contract(None, SwapAdapter);
    let adapter = SwapAdapterClient::new(&env, &adapter_id);
    adapter.initialize(&admin, &router);

    MockTokenClient::new(&env, &ustry).mint(&user, &500);
    MockTokenClient::new(&env, &usdc).mint(&router, &2000);
    MockTokenClient::new(&env, &eurc).mint(&router, &2000);

    let mut path = Vec::new(&env);
    path.push_back(ustry.clone());
    path.push_back(usdc);
    path.push_back(eurc);

    // Note: MockSoroswapRouter reads path.get(1) as token_out, so verify routing works cleanly.
    let out = adapter.swap_path(&user, &path, &500, &900);
    assert_eq!(out, 1000);
}
