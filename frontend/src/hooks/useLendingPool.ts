"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CONTRACT_IDS, SUPPORTED_ASSETS } from "@/lib/constants";
import { invokeContract, readContract } from "@/lib/contract-call";
import { parseUnits } from "@/lib/format";
import { useWallet } from "@/hooks/useWallet";

export interface HealthFactor {
  healthFactor: bigint;
  totalCollateralUsd: bigint;
  totalDebtUsd: bigint;
}

export interface LendingPoolActionParams {
  from: string;
  asset: string;
  amount: string;
  decimals?: number;
}

function toBigInt(value: unknown): bigint {
  return typeof value === "bigint"
    ? value
    : typeof value === "number"
      ? BigInt(value)
      : typeof value === "string"
        ? BigInt(value)
        : 0n;
}

function resolveDecimals(assetAddress: string, explicitDecimals?: number): number {
  if (typeof explicitDecimals === "number") return explicitDecimals;
  const matched = SUPPORTED_ASSETS.find((a) => a.address === assetAddress);
  return matched?.decimals ?? 7;
}

export function useTotalCollateral(address: string) {
  return useQuery({
    queryKey: ["lendingPool", "totalCollateral", address],
    queryFn: async () => {
      if (!address || !CONTRACT_IDS.lendingPool) return 0n;
      const result = await readContract({
        contractId: CONTRACT_IDS.lendingPool,
        method: "get_total_collateral_usd",
        args: [address],
      });
      return result.isOk ? toBigInt(result.value) : 0n;
    },
    enabled: Boolean(address) && Boolean(CONTRACT_IDS.lendingPool),
  });
}

export function useTotalDebt(address: string) {
  return useQuery({
    queryKey: ["lendingPool", "totalDebt", address],
    queryFn: async () => {
      if (!address || !CONTRACT_IDS.lendingPool) return 0n;
      const result = await readContract({
        contractId: CONTRACT_IDS.lendingPool,
        method: "get_total_debt_usd",
        args: [address],
      });
      return result.isOk ? toBigInt(result.value) : 0n;
    },
    enabled: Boolean(address) && Boolean(CONTRACT_IDS.lendingPool),
  });
}

export function useHealthFactor(address: string) {
  return useQuery<HealthFactor>({
    queryKey: ["lendingPool", "healthFactor", address],
    queryFn: async () => {
      if (!address || !CONTRACT_IDS.lendingPool) {
        return {
          healthFactor: 0n,
          totalCollateralUsd: 0n,
          totalDebtUsd: 0n,
        };
      }

      const [hfResult, collateralResult, debtResult] = await Promise.all([
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method: "get_health_factor",
          args: [address],
        }),
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method: "get_total_collateral_usd",
          args: [address],
        }),
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method: "get_total_debt_usd",
          args: [address],
        }),
      ]);

      return {
        healthFactor: hfResult.isOk ? toBigInt(hfResult.value) : 0n,
        totalCollateralUsd: collateralResult.isOk
          ? toBigInt(collateralResult.value)
          : 0n,
        totalDebtUsd: debtResult.isOk ? toBigInt(debtResult.value) : 0n,
      };
    },
    enabled: Boolean(address) && Boolean(CONTRACT_IDS.lendingPool),
  });
}

function makeActionMutation({
  method,
  successMessage,
}: {
  method: "deposit" | "borrow" | "repay" | "withdraw";
  successMessage: string;
}) {
  return function useAction() {
    const queryClient = useQueryClient();
    const { signTransaction } = useWallet();

    return useMutation({
      mutationFn: async ({
        from,
        asset,
        amount,
        decimals,
      }: LendingPoolActionParams) => {
        if (!CONTRACT_IDS.lendingPool) {
          throw new Error("LendingPool contract not configured");
        }
        if (!from) {
          throw new Error("Wallet is not connected");
        }
        if (!asset) {
          throw new Error("Asset address is not configured");
        }

        const unitDecimals = resolveDecimals(asset, decimals);
        const amountUnits = parseUnits(amount, unitDecimals);
        if (amountUnits <= 0n) {
          throw new Error("Amount must be greater than zero");
        }

        const txResult = await invokeContract({
          contractId: CONTRACT_IDS.lendingPool,
          method,
          args: [from, asset, amountUnits],
          source: from,
          signTransaction,
        });

        return { from, asset, amount, amountUnits, method, txResult };
      },
      onSuccess: () => {
        queryClient.invalidateQueries({ queryKey: ["lendingPool"] });
        queryClient.invalidateQueries({ queryKey: ["positions"] });
      },
      meta: { successMessage },
    });
  };
}

export const useDeposit = makeActionMutation({
  method: "deposit",
  successMessage: "Deposit submitted successfully",
});
export const useBorrow = makeActionMutation({
  method: "borrow",
  successMessage: "Borrow submitted successfully",
});
export const useRepay = makeActionMutation({
  method: "repay",
  successMessage: "Repay submitted successfully",
});
export const useWithdraw = makeActionMutation({
  method: "withdraw",
  successMessage: "Withdraw submitted successfully",
});
