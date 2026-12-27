export interface UserPosition {
  assetSymbol: string;
  deposited: bigint;
  borrowed: bigint;
  depositValueUsd: bigint;
  borrowValueUsd: bigint;
}

export interface HealthFactorResult {
  value: bigint;
  totalCollateralUsd: bigint;
  totalDebtUsd: bigint;
}

export interface MarketState {
  symbol: string;
  totalSupply: bigint;
  totalBorrow: bigint;
  supplyApy: number;
  borrowApr: number;
  utilization: number;
}

export interface PoolMetadata {
  assetClass: number;
  requiresKyc: boolean;
  isFrozen: boolean;
}

export interface FxRiskConfig {
  issuerAnchor: string;
  currencyCode: string;
  fxVolatilityHaircutBps: number;
  settlementWindowSecs: bigint;
}

export interface PoolSafetyState {
  effectiveSupplyCap: bigint;
  backstopBalance: bigint;
  poolReserve: bigint;
  poolBadDebt: bigint;
  metadata: PoolMetadata | null;
}
