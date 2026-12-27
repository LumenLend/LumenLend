#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, String};

mod mint;
mod burn;

const DEFAULT_DECIMALS: u32 = 7;
/// ~30 days of ledgers (assuming ~5s ledger close time).
pub(crate) const PERSISTENT_BUMP_AMOUNT: u32 = 518_400;
/// Extend TTL when remaining lifetime drops below ~15 days.
pub(crate) const PERSISTENT_LIFETIME_THRESHOLD: u32 = 259_200;

#[contract]
pub struct LToken;

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataKey {
    LendingPool,
    UnderlyingAsset,
    Name,
    Symbol,
    Decimals,
    TotalSupply,
    ExchangeRate,
    TotalUnderlyingDeposited,
    /// Stored in persistent storage for Soroban scalability.
    Balance(Address),
    /// Stored in persistent storage for Soroban scalability.
    Allowance(Address, Address),
    /// Optional expiration ledger for SEP-41 allowances (persistent storage).
    AllowanceExpiry(Address, Address),
}

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserPosition {
    pub deposits: soroban_sdk::Map<Address, i128>,
    pub borrows: soroban_sdk::Map<Address, i128>,
}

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

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetState {
    pub total_deposits: i128,
    pub total_borrows: i128,
    pub last_update_timestamp: u64,
    pub borrow_index: i128,
    pub deposit_index: i128,
}

pub trait LTokenTrait {
    fn initialize(
        env: Env,
        lending_pool: Address,
        underlying_asset: Address,
        name: String,
        symbol: String,
    );
    fn initialize_with_decimals(
        env: Env,
        lending_pool: Address,
        underlying_asset: Address,
        name: String,
        symbol: String,
        decimals: u32,
    );
    fn mint(env: Env, to: Address, amount: i128);
    fn burn(env: Env, from: Address, amount: i128);
    fn balance(env: Env, owner: Address) -> i128;
    fn total_supply(env: Env) -> i128;
    fn underlying_asset(env: Env) -> Address;
    fn exchange_rate(env: Env) -> i128;
    fn name(env: Env) -> String;
    fn symbol(env: Env) -> String;
    fn decimals(env: Env) -> u32;
    fn transfer(env: Env, from: Address, to: Address, amount: i128);
    fn transfer_from(env: Env, spender: Address, from: Address, to: Address, amount: i128);
    fn approve(env: Env, owner: Address, spender: Address, amount: i128);
    fn approve_with_expiration(
        env: Env,
        owner: Address,
        spender: Address,
        amount: i128,
        expiration_ledger: u32,
    );
    fn allowance(env: Env, owner: Address, spender: Address) -> i128;
}

impl LToken {
    fn read_balance(env: &Env, owner: &Address) -> i128 {
        let persistent = env.storage().persistent();
        let key = DataKey::Balance(owner.clone());
        let bal = persistent.get(&key).unwrap_or(0);
        if bal > 0 {
            persistent.extend_ttl(&key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
        }
        bal
    }

    fn write_balance(env: &Env, owner: &Address, amount: i128) {
        let persistent = env.storage().persistent();
        let key = DataKey::Balance(owner.clone());
        if amount == 0 {
            persistent.remove(&key);
        } else {
            persistent.set(&key, &amount);
            persistent.extend_ttl(&key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
        }
    }

    fn read_active_allowance(env: &Env, owner: &Address, spender: &Address) -> i128 {
        let persistent = env.storage().persistent();
        let expiry_key = DataKey::AllowanceExpiry(owner.clone(), spender.clone());
        if let Some(expiry) = persistent.get::<_, u32>(&expiry_key) {
            if env.ledger().sequence() > expiry {
                return 0;
            }
        }
        let key = DataKey::Allowance(owner.clone(), spender.clone());
        let val = persistent.get(&key).unwrap_or(0);
        if val > 0 {
            persistent.extend_ttl(&key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
        }
        val
    }
}

#[contractimpl]
impl LTokenTrait for LToken {
    fn initialize(
        env: Env,
        lending_pool: Address,
        underlying_asset: Address,
        name: String,
        symbol: String,
    ) {
        Self::initialize_with_decimals(
            env,
            lending_pool,
            underlying_asset,
            name,
            symbol,
            DEFAULT_DECIMALS,
        );
    }

    fn initialize_with_decimals(
        env: Env,
        lending_pool: Address,
        underlying_asset: Address,
        name: String,
        symbol: String,
        decimals: u32,
    ) {
        let storage = env.storage().instance();
        let existing: Option<Address> = storage.get(&DataKey::LendingPool);
        if existing.is_some() {
            panic!("LToken: already initialized");
        }
        storage.set(&DataKey::LendingPool, &lending_pool);
        storage.set(&DataKey::UnderlyingAsset, &underlying_asset);
        storage.set(&DataKey::Name, &name);
        storage.set(&DataKey::Symbol, &symbol);
        storage.set(&DataKey::Decimals, &decimals);
        storage.set(&DataKey::TotalSupply, &0i128);
        storage.set(&DataKey::TotalUnderlyingDeposited, &0i128);
        storage.set(&DataKey::ExchangeRate, &1_000_000_000_000_000_000i128);
    }

    fn mint(env: Env, to: Address, amount: i128) {
        mint::mint(env, to, amount)
    }

    fn burn(env: Env, from: Address, amount: i128) {
        burn::burn(env, from, amount)
    }

    fn balance(env: Env, owner: Address) -> i128 {
        Self::read_balance(&env, &owner)
    }

    fn total_supply(env: Env) -> i128 {
        let storage = env.storage().instance();
        storage.get(&DataKey::TotalSupply).unwrap_or(0)
    }

    fn underlying_asset(env: Env) -> Address {
        let storage = env.storage().instance();
        storage
            .get(&DataKey::UnderlyingAsset)
            .expect("LToken: not initialized")
    }

    fn exchange_rate(env: Env) -> i128 {
        let storage = env.storage().instance();
        let total_supply: i128 = storage.get(&DataKey::TotalSupply).unwrap_or(0);
        if total_supply == 0 {
            return 1_000_000_000_000_000_000i128;
        }
        let total_underlying: i128 = storage.get(&DataKey::TotalUnderlyingDeposited).unwrap_or(0);
        if total_underlying == total_supply {
            return 1_000_000_000_000_000_000i128;
        }
        if let Some(prod) = total_underlying.checked_mul(1_000_000_000_000_000_000i128) {
            return prod / total_supply;
        }
        // Fallback for large 18-decimal balances: split to avoid 128-bit overflow.
        let scale = 1_000_000_000_000_000_000i128;
        let q = total_underlying / total_supply;
        let r = total_underlying % total_supply;
        q * scale + (r * scale) / total_supply
    }

    fn name(env: Env) -> String {
        env.storage()
            .instance()
            .get(&DataKey::Name)
            .expect("LToken: not initialized")
    }

    fn symbol(env: Env) -> String {
        env.storage()
            .instance()
            .get(&DataKey::Symbol)
            .expect("LToken: not initialized")
    }

    fn decimals(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Decimals)
            .unwrap_or(DEFAULT_DECIMALS)
    }

    fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        if amount < 0 {
            panic!("LToken: amount must be non-negative");
        }
        from.require_auth();
        let balance = Self::read_balance(&env, &from);
        let new_balance = balance
            .checked_sub(amount)
            .expect("LToken: insufficient balance");
        Self::write_balance(&env, &from, new_balance);

        let to_balance = Self::read_balance(&env, &to);
        let new_to_balance = to_balance
            .checked_add(amount)
            .expect("LToken: balance overflow");
        Self::write_balance(&env, &to, new_to_balance);
    }

    fn transfer_from(env: Env, spender: Address, from: Address, to: Address, amount: i128) {
        if amount < 0 {
            panic!("LToken: amount must be non-negative");
        }
        spender.require_auth();
        let allowance = Self::read_active_allowance(&env, &from, &spender);
        let new_allowance = allowance
            .checked_sub(amount)
            .expect("LToken: insufficient allowance");
        let persistent = env.storage().persistent();
        let allowance_key = DataKey::Allowance(from.clone(), spender.clone());
        if new_allowance == 0 {
            persistent.remove(&allowance_key);
            persistent.remove(&DataKey::AllowanceExpiry(from.clone(), spender.clone()));
        } else {
            persistent.set(&allowance_key, &new_allowance);
        }

        let balance = Self::read_balance(&env, &from);
        let new_balance = balance
            .checked_sub(amount)
            .expect("LToken: insufficient balance");
        Self::write_balance(&env, &from, new_balance);

        let to_balance = Self::read_balance(&env, &to);
        let new_to_balance = to_balance
            .checked_add(amount)
            .expect("LToken: balance overflow");
        Self::write_balance(&env, &to, new_to_balance);
    }

    fn approve(env: Env, owner: Address, spender: Address, amount: i128) {
        if amount < 0 {
            panic!("LToken: amount must be non-negative");
        }
        owner.require_auth();
        let persistent = env.storage().persistent();
        let allowance_key = DataKey::Allowance(owner.clone(), spender.clone());
        let expiry_key = DataKey::AllowanceExpiry(owner, spender);
        if amount == 0 {
            persistent.remove(&allowance_key);
        } else {
            persistent.set(&allowance_key, &amount);
            persistent.extend_ttl(
                &allowance_key,
                PERSISTENT_LIFETIME_THRESHOLD,
                PERSISTENT_BUMP_AMOUNT,
            );
        }
        persistent.remove(&expiry_key);
    }

    fn approve_with_expiration(
        env: Env,
        owner: Address,
        spender: Address,
        amount: i128,
        expiration_ledger: u32,
    ) {
        if amount < 0 {
            panic!("LToken: amount must be non-negative");
        }
        if amount > 0 && expiration_ledger < env.ledger().sequence() {
            panic!("LToken: expiration ledger in the past");
        }
        owner.require_auth();
        let persistent = env.storage().persistent();
        let allowance_key = DataKey::Allowance(owner.clone(), spender.clone());
        let expiry_key = DataKey::AllowanceExpiry(owner, spender);
        if amount == 0 {
            persistent.remove(&allowance_key);
            persistent.remove(&expiry_key);
        } else {
            persistent.set(&allowance_key, &amount);
            persistent.set(&expiry_key, &expiration_ledger);
            persistent.extend_ttl(
                &allowance_key,
                PERSISTENT_LIFETIME_THRESHOLD,
                PERSISTENT_BUMP_AMOUNT,
            );
            persistent.extend_ttl(
                &expiry_key,
                PERSISTENT_LIFETIME_THRESHOLD,
                PERSISTENT_BUMP_AMOUNT,
            );
        }
    }

    fn allowance(env: Env, owner: Address, spender: Address) -> i128 {
        Self::read_active_allowance(&env, &owner, &spender)
    }
}
