use soroban_sdk::{Address, Env};

use crate::{DataKey, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD};

pub fn mint(env: Env, to: Address, amount: i128) {
    if amount < 0 {
        panic!("LToken: amount must be non-negative");
    }

    let instance = env.storage().instance();
    let lending_pool: Address = instance
        .get(&DataKey::LendingPool)
        .expect("LToken: not initialized");
    lending_pool.require_auth();

    let total_supply: i128 = instance.get(&DataKey::TotalSupply).unwrap_or(0);
    let new_total_supply = total_supply
        .checked_add(amount)
        .expect("LToken: total supply overflow");
    instance.set(&DataKey::TotalSupply, &new_total_supply);

    let total_underlying: i128 = instance.get(&DataKey::TotalUnderlyingDeposited).unwrap_or(0);
    let new_total_underlying = total_underlying
        .checked_add(amount)
        .expect("LToken: total underlying overflow");
    instance.set(&DataKey::TotalUnderlyingDeposited, &new_total_underlying);

    let persistent = env.storage().persistent();
    let key = DataKey::Balance(to);
    let balance: i128 = persistent.get(&key).unwrap_or(0);
    let new_balance = balance
        .checked_add(amount)
        .expect("LToken: balance overflow");
    persistent.set(&key, &new_balance);
    persistent.extend_ttl(&key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
}
