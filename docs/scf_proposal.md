# Stellar Community Fund (SCF) Proposal — LumenLend

> **Status:** Draft — this document is the working SCF grant application for
> LumenLend. It is a living document and will be finalized before submission.

## Executive Summary

LumenLend is a **safety-first, modular lending layer for Soroban** focused on
Stellar's real differentiators: FX stablecoins (USDC, EURC, BRLT), tokenized
RWAs/Treasuries, and hardened risk infrastructure. Rather than duplicating a
generic money market, LumenLend prioritizes multi-source oracle hardening,
circuit breakers, dynamic liquidity-fed caps, a share-based bad-debt backstop,
and multi-hop swap-assisted liquidations.

## Problem

- **Oracle & thin-liquidity vulnerability.** Single-feed lending pools on
  illiquid SDEX pairs have suffered costly manipulation exploits (e.g., the
  February 2026 YieldBlox pool incident).
- **FX & RWA risk mismatch.** Anchor-issued stablecoins and tokenized
  treasuries carry FX volatility and settlement-window risk that standard
  crypto pools do not model.
- **Static caps & bad-debt gaps.** Pools need dynamic liquidity-fed supply
  caps and a clear reserve → backstop → bad-debt waterfall before onboarding
  institutional capital.
- **Multi-hop liquidation routing.** Non-USD collateral/debt pairs require
  explicit multi-hop DEX paths (`[USTRY, USDC, EURC]`) rather than assuming
  direct liquidity.

## Solution

1. **Isolated & permissioned pools** with `PoolMetadata` compliance flags and
   emergency freeze controls (`set_pool_frozen`).
2. **Hardened `PriceOracle`** — multi-source median aggregation, deviation
   limits, staleness checks, min/max depeg/NAV bounds, thin-liquidity floors,
   pause circuit breakers, and fail-closed admin auth.
3. **Dynamic liquidity-fed supply caps** — `min(static_cap, oracle_liquidity * cap_bps / price)`.
4. **Bad-debt backstop module** — share-based insurance stake pool draining
   `PoolReserve` → `PoolBackstopAssets` → `PoolBadDebt` on uncollateralized debt.
5. **Anchor FX/RWA risk configs** — volatility haircuts applied in health
   factor calculation (`FxRiskConfig`).
6. **Multi-hop swap-assisted liquidations** via `SwapAdapter.swap_path` and
   `LiquidationEngine.liquidate_with_swap_path`.
7. **Scalable SEP-41 `LToken`** using `persistent()` storage for balances and
   allowances, metadata getters, and expiring approvals.

## Why It Works on Stellar

- Fast finality (~5s) and sub-cent fees make frequent lending/liquidation
  interactions viable.
- Native asset support (XLM is network-native; USDC/EURC are ubiquitous).
- The **Reflector** decentralized oracle network provides the price
  infrastructure required for a safe lending protocol — a chance to ship an
  on-chain lending primitive without bootstrapping oracles from scratch.
- Soroban's Rust/Sorosense deterministic execution model reduces the attack
  surface versus general-purpose VMs.

## Architecture (Summary)

See [architecture.md](architecture.md) for full detail.

```
LendingPool ──► LToken          LendingPool ──► PriceOracle (Reflector)
    │                ▲               │
    └──► InterestRateModel  LiquidationEngine ──► LendingPool.execute_liquidation
```

- Contract split isolates risk: price logic, rate logic, receipt tokens, and
  the liquidation engine are separate, individually upgradeable-only-by-redeploy.
- Cross-contract calls use Soroban's typed contract-interface system.
- All math is 18-decimal fixed point with checked arithmetic.

## Roadmap & Milestones

Phase 1 (this grant):
- [x] Workspace, `InterestRateModel`, `LToken`, and core `LendingPool`
      (deposit/borrow/repay/withdraw + health factor)
- [x] `PriceOracle` (Reflector wrapper) and `LiquidationEngine`
- [x] Integration test suite across all contracts
- [x] Frontend MVP (markets, supply, borrow, positions)
- [x] Testnet deployment scripts and TypeScript bindings
- [ ] Independent security audit (pre-mainnet gate)
- [ ] Bug bounty launch
- [ ] Frontend test coverage ≥ 80%, expanded fuzz/edge-case tests
- [ ] Mainnet deployment

Phase 2 (post-audit):
- Governance/DAO migration path
- Flash loans, additional assets (EURC, wBTC/wETH via bridge)
- Liquidation bot reference implementation
- Institutional permissioned pools

## Funding Request

TBD — to be filled with a defined milestone breakdown. Requested funds cover
audit costs, testnet rewards, and sustained maintenance.

## Impact

- First permissionless lending primitive on Soroban → unlocks the ecosystem's
  DeFi flywheel (leverage, structured products, yield aggregators).
- Composability via SEP-41 lTokens.
- Reference security-hardening practices for the emerging Soroban DeFi stack
  (staleness checks, close factors, over-collateralization).

## Team & Contact

TBD — maintainers will be listed here at submission time. Contact:
[Telegram](https://t.me/lumenlend) · [Twitter](https://twitter.com/lumenlend)