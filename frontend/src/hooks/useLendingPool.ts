"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CONTRACT_IDS, REFRESH_INTERVAL_MS, SUPPORTED_ASSETS } from "@/lib/constants";
import { invokeContract, readContract } from "@/lib/contract-call";
import { parseUnits } from "@/lib/format";
import { useWallet } from "@/hooks/useWallet";

export interface HealthFactor {
  healthFactor: bigint;
  totalCollateralUsd: bigint;
  totalDebtUsd: bigint;
}

export interface PoolMarketInfo {
  symbol: string;
  totalDeposits: bigint;
  totalBorrows: bigint;
  borrowApr: bigint;
  supplyApy: bigint;
}

export interface LendingPoolActionParams {
  from: string;
  asset: string;
  amount: string;
  decimals?: number;
  poolId?: number;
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

export function useTotalCollateral(address: string, poolId = 0) {
  return useQuery({
    queryKey: ["lendingPool", "totalCollateral", poolId, address],
    queryFn: async () => {
      if (!address || !CONTRACT_IDS.lendingPool) return 0n;
      const result = await readContract({
        contractId: CONTRACT_IDS.lendingPool,
        method:
          poolId > 0
            ? "get_pool_total_collateral_usd"
            : "get_total_collateral_usd",
        args: poolId > 0 ? [poolId, address] : [address],
      });
      return result.isOk ? toBigInt(result.value) : 0n;
    },
    enabled: Boolean(address) && Boolean(CONTRACT_IDS.lendingPool),
  });
}

export function useTotalDebt(address: string, poolId = 0) {
  return useQuery({
    queryKey: ["lendingPool", "totalDebt", poolId, address],
    queryFn: async () => {
      if (!address || !CONTRACT_IDS.lendingPool) return 0n;
      const result = await readContract({
        contractId: CONTRACT_IDS.lendingPool,
        method:
          poolId > 0 ? "get_pool_total_debt_usd" : "get_total_debt_usd",
        args: poolId > 0 ? [poolId, address] : [address],
      });
      return result.isOk ? toBigInt(result.value) : 0n;
    },
    enabled: Boolean(address) && Boolean(CONTRACT_IDS.lendingPool),
  });
}

export function useHealthFactor(address: string, poolId = 0) {
  return useQuery<HealthFactor>({
    queryKey: ["lendingPool", "healthFactor", poolId, address],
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
          method: poolId > 0 ? "get_pool_health_factor" : "get_health_factor",
          args: poolId > 0 ? [poolId, address] : [address],
        }),
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method:
            poolId > 0
              ? "get_pool_total_collateral_usd"
              : "get_total_collateral_usd",
          args: poolId > 0 ? [poolId, address] : [address],
        }),
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method:
            poolId > 0 ? "get_pool_total_debt_usd" : "get_total_debt_usd",
          args: poolId > 0 ? [poolId, address] : [address],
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

export function usePoolMarkets(poolId = 0) {
  return useQuery<PoolMarketInfo[]>({
    queryKey: ["lendingPool", "poolMarkets", poolId],
    queryFn: async () => {
      return Promise.all(
        SUPPORTED_ASSETS.map(async (asset) => {
          if (!CONTRACT_IDS.lendingPool || !asset.address) {
            return {
              symbol: asset.symbol,
              totalDeposits: 0n,
              totalBorrows: 0n,
              borrowApr: 0n,
              supplyApy: 0n,
            };
          }

          const totalsRes = await readContract({
            contractId: CONTRACT_IDS.lendingPool,
            method: "get_pool_asset_totals",
            args: [poolId, asset.address],
          });

          let totalDeposits = 0n;
          let totalBorrows = 0n;
          if (totalsRes.isOk && Array.isArray(totalsRes.value)) {
            totalDeposits = toBigInt(totalsRes.value[0]);
            totalBorrows = toBigInt(totalsRes.value[1]);
          }

          let borrowApr = 0n;
          let supplyApy = 0n;
          if (CONTRACT_IDS.interestRateModel && totalDeposits > 0n) {
            const [borrowRes, supplyRes] = await Promise.all([
              readContract({
                contractId: CONTRACT_IDS.interestRateModel,
                method: "get_borrow_rate",
                args: [totalDeposits, totalBorrows],
              }),
              readContract({
                contractId: CONTRACT_IDS.interestRateModel,
                method: "get_supply_rate",
                args: [totalDeposits, totalBorrows, 1000],
              }),
            ]);
            if (borrowRes.isOk) borrowApr = toBigInt(borrowRes.value);
            if (supplyRes.isOk) supplyApy = toBigInt(supplyRes.value);
          }

          return {
            symbol: asset.symbol,
            totalDeposits,
            totalBorrows,
            borrowApr,
            supplyApy,
          };
        })
      );
    },
    refetchInterval: REFRESH_INTERVAL_MS,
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
        poolId = 0,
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

        const contractMethod = poolId > 0 ? `${method}_in_pool` : method;
        const args =
          poolId > 0
            ? [poolId, from, asset, amountUnits]
            : [from, asset, amountUnits];

        const txResult = await invokeContract({
          contractId: CONTRACT_IDS.lendingPool,
          method: contractMethod,
          args,
          source: from,
          signTransaction,
        });

        return { from, asset, amount, amountUnits, poolId, method: contractMethod, txResult };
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

export interface BackstopActionParams {
  from: string;
  asset: string;
  amount: string;
  decimals?: number;
  poolId?: number;
}

export interface PoolSafetyInfo {
  effectiveSupplyCap: bigint;
  backstopBalance: bigint;
  poolReserve: bigint;
  poolBadDebt: bigint;
}

export function usePoolSafetyInfo(poolId: number, asset: string) {
  return useQuery<PoolSafetyInfo>({
    queryKey: ["lendingPool", "safety", poolId, asset],
    queryFn: async () => {
      if (!asset || !CONTRACT_IDS.lendingPool) {
        return {
          effectiveSupplyCap: 0n,
          backstopBalance: 0n,
          poolReserve: 0n,
          poolBadDebt: 0n,
        };
      }

      const [capRes, backstopRes, reserveRes, badDebtRes] = await Promise.all([
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method: "get_effective_supply_cap",
          args: [poolId, asset],
        }),
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method: "get_backstop_balance",
          args: [poolId, asset],
        }),
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method: "get_pool_reserve",
          args: [poolId, asset],
        }),
        readContract({
          contractId: CONTRACT_IDS.lendingPool,
          method: "get_pool_bad_debt",
          args: [poolId, asset],
        }),
      ]);

      return {
        effectiveSupplyCap: capRes.isOk ? toBigInt(capRes.value) : 0n,
        backstopBalance: backstopRes.isOk ? toBigInt(backstopRes.value) : 0n,
        poolReserve: reserveRes.isOk ? toBigInt(reserveRes.value) : 0n,
        poolBadDebt: badDebtRes.isOk ? toBigInt(badDebtRes.value) : 0n,
      };
    },
    enabled: Boolean(asset) && Boolean(CONTRACT_IDS.lendingPool),
    refetchInterval: REFRESH_INTERVAL_MS,
  });
}

export function useUserBackstopShares(
  poolId: number,
  staker: string,
  asset: string
) {
  return useQuery({
    queryKey: ["lendingPool", "backstopShares", poolId, staker, asset],
    queryFn: async () => {
      if (!staker || !asset || !CONTRACT_IDS.lendingPool) return 0n;
      const res = await readContract({
        contractId: CONTRACT_IDS.lendingPool,
        method: "get_user_backstop_shares",
        args: [poolId, staker, asset],
      });
      return res.isOk ? toBigInt(res.value) : 0n;
    },
    enabled: Boolean(staker) && Boolean(asset) && Boolean(CONTRACT_IDS.lendingPool),
  });
}

export function useDepositBackstop() {
  const queryClient = useQueryClient();
  const { signTransaction } = useWallet();

  return useMutation({
    mutationFn: async ({
      from,
      asset,
      amount,
      decimals,
      poolId = 0,
    }: BackstopActionParams) => {
      if (!CONTRACT_IDS.lendingPool) {
        throw new Error("LendingPool contract not configured");
      }
      const amountUnits = parseUnits(amount, resolveDecimals(asset, decimals));
      if (amountUnits <= 0n) {
        throw new Error("Amount must be greater than zero");
      }
      return invokeContract({
        contractId: CONTRACT_IDS.lendingPool,
        method: "deposit_backstop",
        args: [poolId, from, asset, amountUnits],
        source: from,
        signTransaction,
      });
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ["lendingPool"] });
    },
  });
}

export function useWithdrawBackstop() {
  const queryClient = useQueryClient();
  const { signTransaction } = useWallet();

  return useMutation({
    mutationFn: async ({
      from,
      asset,
      amount,
      decimals,
      poolId = 0,
    }: BackstopActionParams) => {
      if (!CONTRACT_IDS.lendingPool) {
        throw new Error("LendingPool contract not configured");
      }
      const shareUnits = parseUnits(amount, resolveDecimals(asset, decimals));
      if (shareUnits <= 0n) {
        throw new Error("Shares must be greater than zero");
      }
      return invokeContract({
        contractId: CONTRACT_IDS.lendingPool,
        method: "withdraw_backstop",
        args: [poolId, from, asset, shareUnits],
        source: from,
        signTransaction,
      });
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ["lendingPool"] });
    },
  });
}
