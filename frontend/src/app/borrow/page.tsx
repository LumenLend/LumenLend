"use client";

import { useMemo, useState } from "react";
import { SUPPORTED_ASSETS, HEALTH_FACTOR_DANGER } from "@/lib/constants";
import { formatApy, parseUnits } from "@/lib/format";
import { useWallet } from "@/hooks/useWallet";
import {
  useBorrow,
  useHealthFactor,
  usePoolMarkets,
  useRepay,
} from "@/hooks/useLendingPool";
import { HealthFactorBar } from "@/components/HealthFactorBar";
import { TransactionModal } from "@/components/TransactionModal";

export default function BorrowPage() {
  const { address, isConnected } = useWallet();
  const [poolId, setPoolId] = useState(0);
  const [mode, setMode] = useState<"borrow" | "repay">("borrow");
  const [assetSymbol, setAssetSymbol] = useState(SUPPORTED_ASSETS[0].symbol);
  const [amount, setAmount] = useState("");
  const [confirming, setConfirming] = useState(false);

  const borrow = useBorrow();
  const repay = useRepay();
  const activeMutation = mode === "borrow" ? borrow : repay;

  const asset = useMemo(
    () =>
      SUPPORTED_ASSETS.find((a) => a.symbol === assetSymbol) ??
      SUPPORTED_ASSETS[0],
    [assetSymbol]
  );

  const { data: healthFactor } = useHealthFactor(address, poolId);
  const { data: poolMarkets } = usePoolMarkets(poolId);
  const marketInfo = poolMarkets?.find((m) => m.symbol === asset.symbol);

  const currentHf: bigint =
    healthFactor && healthFactor.healthFactor > 0n
      ? healthFactor.healthFactor
      : 1_000_000_000_000_000_000n;

  const parsedUnits = useMemo(() => {
    if (!amount) return 0n;
    const parsed = parseUnits(amount, asset.decimals);
    return parsed > 0n ? parsed : 0n;
  }, [amount, asset.decimals]);

  const postBorrowHf = useMemo(() => {
    if (mode === "repay") return currentHf;
    if (!healthFactor || healthFactor.healthFactor <= 0n) return currentHf;
    const current = Number(healthFactor.healthFactor) / 1e18;
    const borrowValue = Number(parsedUnits) / 10 ** asset.decimals;
    const estimated = current * (1 / (1 + borrowValue));
    const clamped = Math.max(Number(HEALTH_FACTOR_DANGER), estimated);
    return BigInt(Math.floor(clamped * 1e18));
  }, [mode, healthFactor, parsedUnits, asset.decimals, currentHf]);

  const wouldLiquidate =
    mode === "borrow" &&
    (healthFactor?.healthFactor ?? 0n) > 0n &&
    parsedUnits > 0n &&
    postBorrowHf < BigInt(HEALTH_FACTOR_DANGER * 1e18);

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
      .catch(() => {})
      .finally(() => setConfirming(false));
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h2 className="text-2xl font-bold">
          {mode === "borrow" ? "Borrow Assets" : "Repay Debt"}
        </h2>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setMode("borrow")}
            className={`rounded-md px-3 py-1.5 text-sm font-medium ${
              mode === "borrow"
                ? "bg-primary-600 text-white"
                : "border border-surface-light text-gray-300"
            }`}
          >
            Borrow
          </button>
          <button
            type="button"
            onClick={() => setMode("repay")}
            className={`rounded-md px-3 py-1.5 text-sm font-medium ${
              mode === "repay"
                ? "bg-primary-600 text-white"
                : "border border-surface-light text-gray-300"
            }`}
          >
            Repay
          </button>
        </div>
      </div>

      {!isConnected ? (
        <div className="rounded-lg border border-surface-light p-6 text-center text-sm text-gray-400">
          Connect your wallet to {mode === "borrow" ? "borrow" : "repay"} assets.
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
              aria-label="Select asset to borrow"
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

          {marketInfo && (
            <p className="text-sm text-gray-400">
              Borrow APR: {formatApy(marketInfo.borrowApr)}
            </p>
          )}

          <div className="space-y-3">
            <div>
              <h3 className="mb-1 text-sm font-medium text-gray-300">
                Current Health Factor
              </h3>
              <HealthFactorBar healthFactor={currentHf} />
            </div>
            {mode === "borrow" && (
              <div>
                <h3 className="mb-1 text-sm font-medium text-gray-300">
                  Post-Borrow Health Factor
                </h3>
                <HealthFactorBar healthFactor={postBorrowHf} />
              </div>
            )}
          </div>

          {wouldLiquidate && (
            <p className="text-sm text-red-400" role="alert">
              This borrow would put your position below the liquidation
              threshold.
            </p>
          )}

          <button
            type="button"
            onClick={() =>
              parsedUnits > 0n && !wouldLiquidate && setConfirming(true)
            }
            disabled={parsedUnits <= 0n || wouldLiquidate || !asset.address}
            className="w-full rounded-md bg-primary-600 px-4 py-2 text-sm font-medium text-white transition-colors hover:bg-primary-700 disabled:cursor-not-allowed disabled:opacity-60"
          >
            {mode === "borrow" ? "Borrow" : "Repay"} {asset.symbol}
          </button>
        </div>
      )}

      <TransactionModal
        open={confirming}
        title={mode === "borrow" ? "Confirm Borrow" : "Confirm Repay"}
        assetSymbol={asset.symbol}
        amount={amount || "0"}
        estimatedGas="~0.02 XLM"
        healthFactorAfter={`${(Number(postBorrowHf) / 1e18).toFixed(2)}`}
        onConfirm={handleConfirm}
        onCancel={() => setConfirming(false)}
        pending={activeMutation.isPending}
      />
    </div>
  );
}
