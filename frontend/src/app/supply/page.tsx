"use client";

import { useMemo, useState } from "react";
import { SUPPORTED_ASSETS } from "@/lib/constants";
import { formatApy, formatUnits, parseUnits } from "@/lib/format";
import { useWallet } from "@/hooks/useWallet";
import {
  useDeposit,
  useHealthFactor,
  usePoolMarkets,
  useWithdraw,
} from "@/hooks/useLendingPool";
import { HealthFactorBar } from "@/components/HealthFactorBar";
import { TransactionModal } from "@/components/TransactionModal";

export default function SupplyPage() {
  const { address, isConnected } = useWallet();
  const [poolId, setPoolId] = useState(0);
  const [mode, setMode] = useState<"supply" | "withdraw">("supply");
  const [assetSymbol, setAssetSymbol] = useState(SUPPORTED_ASSETS[0].symbol);
  const [amount, setAmount] = useState("");
  const [confirming, setConfirming] = useState(false);

  const deposit = useDeposit();
  const withdraw = useWithdraw();
  const activeMutation = mode === "supply" ? deposit : withdraw;

  const asset = useMemo(
    () => SUPPORTED_ASSETS.find((a) => a.symbol === assetSymbol) ?? SUPPORTED_ASSETS[0],
    [assetSymbol]
  );

  const { data: healthFactor } = useHealthFactor(address, poolId);
  const { data: poolMarkets } = usePoolMarkets(poolId);
  const marketInfo = poolMarkets?.find((m) => m.symbol === asset.symbol);

  const parsedAmount = useMemo(() => {
    if (!amount) return 0n;
    const parsed = parseUnits(amount, asset.decimals);
    return parsed > 0n ? parsed : 0n;
  }, [amount, asset.decimals]);

  const apyPreview = marketInfo
    ? `Supply APY: ${formatApy(marketInfo.supplyApy)} · Pool Liquidity: ${formatUnits(
        marketInfo.totalDeposits - marketInfo.totalBorrows,
        asset.decimals
      )} ${asset.symbol}`
    : "Est. APY: —";

  function handleConfirm() {
    if (!address || !asset.address) return;
    setConfirming(true);
    activeMutation
      .mutateAsync({
        from: address,
        asset: asset.address,
        amount,
        decimals: asset.decimals,
        poolId,
      })
      .catch(() => {
        // surface error via UI state
      })
      .finally(() => setConfirming(false));
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h2 className="text-2xl font-bold">
          {mode === "supply" ? "Supply Assets" : "Withdraw Assets"}
        </h2>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setMode("supply")}
            className={`rounded-md px-3 py-1.5 text-sm font-medium ${
              mode === "supply"
                ? "bg-primary-600 text-white"
                : "border border-surface-light text-gray-300"
            }`}
          >
            Supply
          </button>
          <button
            type="button"
            onClick={() => setMode("withdraw")}
            className={`rounded-md px-3 py-1.5 text-sm font-medium ${
              mode === "withdraw"
                ? "bg-primary-600 text-white"
                : "border border-surface-light text-gray-300"
            }`}
          >
            Withdraw
          </button>
        </div>
      </div>

      {!isConnected ? (
        <div className="rounded-lg border border-surface-light p-6 text-center text-sm text-gray-400">
          Connect your wallet to {mode === "supply" ? "supply" : "withdraw"} assets.
        </div>
      ) : (
        <div className="max-w-lg space-y-4 rounded-lg border border-surface-light bg-surface-light/40 p-6">
          <label className="block">
            <span className="text-sm font-medium text-gray-300">Pool</span>
            <select
              value={poolId}
              onChange={(e) => setPoolId(Number(e.target.value))}
              className="mt-1 w-full rounded-md border border-surface-light bg-surface px-3 py-2 text-sm"
              aria-label="Select lending pool"
            >
              <option value={0}>Core Pool #0 (Permissionless)</option>
              <option value={1}>Isolated / RWA Pool #1</option>
            </select>
          </label>

          <label className="block">
            <span className="text-sm font-medium text-gray-300">Asset</span>
            <select
              value={assetSymbol}
              onChange={(e) => setAssetSymbol(e.target.value)}
              className="mt-1 w-full rounded-md border border-surface-light bg-surface px-3 py-2 text-sm"
              aria-label="Select asset to supply"
            >
              {SUPPORTED_ASSETS.map((supported) => (
                <option value={supported.symbol} key={supported.symbol}>
                  {supported.symbol} — {supported.name}
                </option>
              ))}
            </select>
          </label>

          <label className="block">
            <span className="text-sm font-medium text-gray-300">
              Amount ({asset.symbol})
            </span>
            <input
              type="number"
              min="0"
              step="any"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              placeholder="0.0"
              className="mt-1 w-full rounded-md border border-surface-light bg-surface px-3 py-2 text-sm"
              aria-label={`Amount of ${asset.symbol} to ${mode}`}
            />
          </label>

          <p className="text-sm text-gray-400">{apyPreview}</p>

          {(healthFactor?.healthFactor ?? 0n) > 0n && (
            <HealthFactorBar
              healthFactor={
                healthFactor?.healthFactor ?? 1_000_000_000_000_000_000n
              }
            />
          )}

          <button
            type="button"
            onClick={() => parsedAmount > 0n && setConfirming(true)}
            disabled={parsedAmount <= 0n || !asset.address}
            className="w-full rounded-md bg-primary-600 px-4 py-2 text-sm font-medium text-white transition-colors hover:bg-primary-700 disabled:cursor-not-allowed disabled:opacity-60"
          >
            {mode === "supply" ? "Supply" : "Withdraw"} {asset.symbol}
          </button>
        </div>
      )}

      <TransactionModal
        open={confirming}
        title={mode === "supply" ? "Confirm Supply" : "Confirm Withdraw"}
        assetSymbol={asset.symbol}
        amount={amount || "0"}
        estimatedGas="~0.02 XLM"
        onConfirm={handleConfirm}
        onCancel={() => setConfirming(false)}
        pending={activeMutation.isPending}
      />
    </div>
  );
}
