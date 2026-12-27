use soroban_sdk::{Address, Env};

use crate::DataKey;

pub fn burn(env: Env, from: Address, amount: i128) {
    if amount < 0 {
        panic!("LToken: amount must be non-negative");
    }

    let instance = env.storage().instance();
    let lending_pool: Address = instance
        .get(&DataKey::LendingPool)
        .expect("LToken: not initialized");
    lending_pool.require_auth();

    let persistent = env.storage().persistent();
    let key = DataKey::Balance(from);
    let balance: i128 = persistent.get(&key).unwrap_or(0);
    let new_balance = balance
        .checked_sub(amount)
        .expect("LToken: insufficient balance");
    if new_balance == 0 {
        persistent.remove(&key);
    } else {
        persistent.set(&key, &new_balance);
    }

    let total_supply: i128 = instance.get(&DataKey::TotalSupply).unwrap_or(0);
    let new_total_supply = total_supply
        .checked_sub(amount)
        .expect("LToken: total supply underflow");
    instance.set(&DataKey::TotalSupply, &new_total_supply);

    let total_underlying: i128 = instance.get(&DataKey::TotalUnderlyingDeposited).unwrap_or(0);
    let new_total_underlying = total_underlying.saturating_sub(amount);
    instance.set(&DataKey::TotalUnderlyingDeposited, &new_total_underlying);
}
