#![no_std]

use soroban_sdk::{
    contract, contractimpl, contracttype, Address, Env, IntoVal, Symbol, Val, Vec,
};

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataKey {
    Admin,
    Router,
}

pub trait SwapAdapterTrait {
    /// Initialize the adapter with an admin and a DEX router (e.g. Soroswap Router).
    fn initialize(env: Env, admin: Address, router: Address);

    /// Update the underlying DEX router address (admin only).
    fn set_router(env: Env, router: Address);

    /// Returns the configured DEX router address.
    fn get_router(env: Env) -> Address;

    /// Swap `amount_in` of `token_in` for at least `min_amount_out` of `token_out`,
    /// pulling `token_in` from `from` and delivering `token_out` back to `from`.
    fn swap(
        env: Env,
        from: Address,
        token_in: Address,
        token_out: Address,
        amount_in: i128,
        min_amount_out: i128,
    ) -> i128;
}

#[contract]
pub struct SwapAdapter;

#[contractimpl]
impl SwapAdapterTrait for SwapAdapter {
    fn initialize(env: Env, admin: Address, router: Address) {
        let storage = env.storage().instance();
        if storage.has(&DataKey::Admin) {
            panic!("SwapAdapter: already initialized");
        }
        storage.set(&DataKey::Admin, &admin);
        storage.set(&DataKey::Router, &router);
    }

    fn set_router(env: Env, router: Address) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("SwapAdapter: not initialized");
        admin.require_auth();
        env.storage().instance().set(&DataKey::Router, &router);
    }

    fn get_router(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::Router)
            .expect("SwapAdapter: not initialized")
    }

    fn swap(
        env: Env,
        from: Address,
        token_in: Address,
        token_out: Address,
        amount_in: i128,
        min_amount_out: i128,
    ) -> i128 {
        from.require_auth();
        if amount_in <= 0 {
            panic!("SwapAdapter: amount_in must be positive");
        }

        let router: Address = env
            .storage()
            .instance()
            .get(&DataKey::Router)
            .expect("SwapAdapter: not initialized");

        let self_addr = env.current_contract_address();

        // Pull input tokens from `from` (e.g., LiquidationEngine).
        let pull_args: Vec<Val> = (self_addr.clone(), from.clone(), self_addr.clone(), amount_in).into_val(&env);
        env.invoke_contract::<()>(&token_in, &Symbol::new(&env, "transfer_from"), pull_args);

        // Approve router to spend `amount_in` of `token_in`.
        let expiration_ledger = env.ledger().sequence() + 100;
        let approve_args: Vec<Val> = (
            self_addr.clone(),
            router.clone(),
            amount_in,
            expiration_ledger,
        )
            .into_val(&env);
        env.invoke_contract::<()>(&token_in, &Symbol::new(&env, "approve"), approve_args);

        // Route swap via Soroswap-compatible `swap_exact_tokens_for_tokens`.
        let mut path = Vec::new(&env);
        path.push_back(token_in.clone());
        path.push_back(token_out.clone());
        let deadline = env.ledger().timestamp() + 300;

        let swap_args: Vec<Val> = (
            amount_in,
            min_amount_out,
            path,
            from.clone(),
            deadline,
        )
            .into_val(&env);
        let amounts = env.invoke_contract::<Vec<i128>>(
            &router,
            &Symbol::new(&env, "swap_exact_tokens_for_tokens"),
            swap_args,
        );

        let amount_out = amounts
            .get(amounts.len().saturating_sub(1))
            .expect("SwapAdapter: empty router response");
        if amount_out < min_amount_out {
            panic!("SwapAdapter: insufficient output amount");
        }

        env.events().publish(
            (Symbol::new(&env, "swap"), from, token_in, token_out),
            amount_out,
        );

        amount_out
    }
}
