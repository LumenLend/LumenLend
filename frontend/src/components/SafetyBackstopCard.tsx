"use client";

import { useState } from "react";
import { SUPPORTED_ASSETS } from "@/lib/constants";
import { formatUnits } from "@/lib/format";
import { useWallet } from "@/hooks/useWallet";
import {
  useDepositBackstop,
  usePoolSafetyInfo,
  useUserBackstopShares,
  useWithdrawBackstop,
} from "@/hooks/useLendingPool";

interface SafetyBackstopCardProps {
  poolId?: number;
}

export function SafetyBackstopCard({ poolId = 0 }: SafetyBackstopCardProps) {
  const { address, isConnected } = useWallet();
  const [selectedSymbol, setSelectedSymbol] = useState(
    SUPPORTED_ASSETS[0]?.symbol ?? "XLM"
  );
  const [amount, setAmount] = useState("");
  const [status, setStatus] = useState<string | null>(null);

  const asset =
    SUPPORTED_ASSETS.find((a) => a.symbol === selectedSymbol) ??
    SUPPORTED_ASSETS[0];

  const { data: safety } = usePoolSafetyInfo(poolId, asset?.address ?? "");
  const { data: userShares } = useUserBackstopShares(
    poolId,
    address,
    asset?.address ?? ""
  );
  const depositBackstop = useDepositBackstop();
  const withdrawBackstop = useWithdrawBackstop();

  const isSubmitting = depositBackstop.isPending || withdrawBackstop.isPending;

  async function handleDeposit() {
    if (!asset?.address || !amount) return;
    setStatus(null);
    try {
      await depositBackstop.mutateAsync({
        from: address,
        asset: asset.address,
        amount,
        decimals: asset.decimals,
        poolId,
      });
      setAmount("");
      setStatus(`Staked ${amount} ${asset.symbol} into backstop.`);
    } catch (err) {
      setStatus(err instanceof Error ? err.message : "Backstop deposit failed.");
    }
  }

  async function handleWithdraw() {
    if (!asset?.address || !amount) return;
    setStatus(null);
    try {
      await withdrawBackstop.mutateAsync({
        from: address,
        asset: asset.address,
        amount,
        decimals: asset.decimals,
        poolId,
      });
      setAmount("");
      setStatus(`Withdrew ${amount} shares from backstop.`);
    } catch (err) {
      setStatus(err instanceof Error ? err.message : "Backstop withdraw failed.");
    }
  }

  return (
    <section className="rounded-lg border border-surface-light bg-surface-light/40 p-4 space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-lg font-semibold">
            Safety &amp; Bad-Debt Backstop (Pool #{poolId})
          </h3>
          <p className="text-xs text-gray-400">
            Waterfall: Protocol Reserves → Backstop Stake Pool → Bad Debt
          </p>
        </div>
        <select
          value={selectedSymbol}
          onChange={(e) => setSelectedSymbol(e.target.value)}
          className="rounded-md border border-surface-light bg-surface px-3 py-1.5 text-sm"
          aria-label="Select backstop asset"
        >
          {SUPPORTED_ASSETS.map((a) => (
            <option key={a.symbol} value={a.symbol}>
              {a.symbol} {a.category === "fx" ? "(FX)" : ""}
            </option>
          ))}
        </select>
      </div>

      <div className="grid gap-3 sm:grid-cols-4 text-sm">
        <div className="rounded-md border border-surface-light p-3">
          <p className="text-xs text-gray-400">Effective Supply Cap</p>
          <p className="mt-1 font-semibold">
            {(safety?.effectiveSupplyCap ?? 0n) === 0n
              ? "Unlimited"
              : `${formatUnits(safety!.effectiveSupplyCap, asset.decimals)} ${asset.symbol}`}
          </p>
        </div>
        <div className="rounded-md border border-surface-light p-3">
          <p className="text-xs text-gray-400">Protocol Reserve</p>
          <p className="mt-1 font-semibold">
            {formatUnits(safety?.poolReserve ?? 0n, asset.decimals)} {asset.symbol}
          </p>
        </div>
        <div className="rounded-md border border-surface-light p-3">
          <p className="text-xs text-gray-400">Backstop Pool</p>
          <p className="mt-1 font-semibold">
            {formatUnits(safety?.backstopBalance ?? 0n, asset.decimals)} {asset.symbol}
          </p>
        </div>
        <div className="rounded-md border border-surface-light p-3">
          <p className="text-xs text-gray-400">Uncovered Bad Debt</p>
          <p className="mt-1 font-semibold text-amber-400">
            {formatUnits(safety?.poolBadDebt ?? 0n, asset.decimals)} {asset.symbol}
          </p>
        </div>
      </div>

      {isConnected && (
        <div className="flex flex-wrap items-center gap-2 pt-1">
          <input
            type="text"
            inputMode="decimal"
            placeholder={`Amount (${asset.symbol})`}
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            className="w-40 rounded-md border border-surface-light bg-surface px-3 py-1.5 text-sm"
            aria-label="Backstop amount"
          />
          <button
            type="button"
            disabled={isSubmitting || !amount}
            onClick={handleDeposit}
            className="rounded-md bg-primary-600 px-3 py-1.5 text-sm font-medium text-white disabled:opacity-50"
          >
            Stake
          </button>
          <button
            type="button"
            disabled={isSubmitting || !amount}
            onClick={handleWithdraw}
            className="rounded-md border border-surface-light px-3 py-1.5 text-sm font-medium disabled:opacity-50"
          >
            Withdraw Shares
          </button>
          <span className="text-xs text-gray-400">
            Your shares: {formatUnits(userShares ?? 0n, asset.decimals)}
          </span>
        </div>
      )}

      {status && <p className="text-xs text-gray-300">{status}</p>}
    </section>
  );
}
