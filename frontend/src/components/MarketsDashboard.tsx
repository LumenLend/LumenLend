"use client";

import { useState } from "react";
import { SUPPORTED_ASSETS } from "@/lib/constants";
import { formatApy, formatUnits, formatUsd } from "@/lib/format";
import { MarketTable, type MarketColumn } from "@/components/MarketTable";
import { SafetyBackstopCard } from "@/components/SafetyBackstopCard";
import { useWallet } from "@/hooks/useWallet";
import {
  usePoolMarkets,
  useTotalCollateral,
  useTotalDebt,
  type PoolMarketInfo,
} from "@/hooks/useLendingPool";
import { usePrices } from "@/hooks/usePrices";

const POOL_OPTIONS = [
  { id: 0, label: "Core Pool #0 (Permissionless)" },
  { id: 1, label: "Isolated / RWA Pool #1" },
];

function marketColumnFor(
  asset: (typeof SUPPORTED_ASSETS)[number],
  poolMarkets: PoolMarketInfo[] | undefined
): MarketColumn {
  const info = poolMarkets?.find((m) => m.symbol === asset.symbol);
  const totalSupply = info?.totalDeposits ?? 0n;
  const totalBorrow = info?.totalBorrows ?? 0n;
  const utilization =
    totalSupply > 0n ? (Number(totalBorrow) / Number(totalSupply)) * 100 : 0;

  return {
    symbol: asset.symbol,
    totalSupply: formatUnits(totalSupply, asset.decimals),
    supplyApy: formatApy(info?.supplyApy ?? 0n),
    totalBorrow: formatUnits(totalBorrow, asset.decimals),
    borrowApr: formatApy(info?.borrowApr ?? 0n),
    utilization: `${utilization.toFixed(2)}%`,
  };
}

export function MarketsDashboard() {
  const { address } = useWallet();
  const [poolId, setPoolId] = useState(0);
  const { data: collateral } = useTotalCollateral(address, poolId);
  const { data: debt } = useTotalDebt(address, poolId);
  const { data: prices } = usePrices();
  const { data: poolMarkets } = usePoolMarkets(poolId);

  const markets = SUPPORTED_ASSETS.map((asset) =>
    marketColumnFor(asset, poolMarkets)
  );

  const vaultTvl = collateral ?? 0n;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h2 className="text-2xl font-bold">Markets</h2>
        <label className="flex items-center gap-2 text-sm text-gray-300">
          <span>Pool:</span>
          <select
            value={poolId}
            onChange={(e) => setPoolId(Number(e.target.value))}
            className="rounded-md border border-surface-light bg-surface px-3 py-1.5 text-sm"
            aria-label="Select lending pool"
          >
            {POOL_OPTIONS.map((p) => (
              <option key={p.id} value={p.id}>
                {p.label}
              </option>
            ))}
          </select>
        </label>
      </div>

      <section className="grid gap-4 sm:grid-cols-3">
        <div className="rounded-lg border border-surface-light bg-surface-light/40 p-4">
          <p className="text-xs uppercase tracking-wider text-gray-400">
            Protocol TVL
          </p>
          <p className="mt-1 text-xl font-semibold">{formatUsd(vaultTvl)}</p>
        </div>
        <div className="rounded-lg border border-surface-light bg-surface-light/40 p-4">
          <p className="text-xs uppercase tracking-wider text-gray-400">
            Your Collateral (Pool #{poolId})
          </p>
          <p className="mt-1 text-xl font-semibold">
            {formatUsd(collateral ?? 0n)}
          </p>
        </div>
        <div className="rounded-lg border border-surface-light bg-surface-light/40 p-4">
          <p className="text-xs uppercase tracking-wider text-gray-400">
            Your Debt (Pool #{poolId})
          </p>
          <p className="mt-1 text-xl font-semibold text-amber-400">
            {formatUsd(debt ?? 0n)}
          </p>
        </div>
      </section>

      <section>
        <MarketTable rows={markets} loading={!prices && !poolMarkets} />
      </section>

      <SafetyBackstopCard poolId={poolId} />
    </div>
  );
}
