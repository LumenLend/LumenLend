import { renderHook, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi, beforeEach } from "vitest";
import type { ReactNode } from "react";

const mockReadContract = vi.fn();
const mockInvokeContract = vi.fn();
const mockSignTransaction = vi.fn();

vi.mock("@/lib/constants", () => ({
  CONTRACT_IDS: {
    lendingPool: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM",
    interestRateModel: "",
    liquidationEngine: "",
    priceOracle: "",
  },
  SUPPORTED_ASSETS: [
    {
      symbol: "XLM",
      name: "Stellar Lumens",
      decimals: 7,
      ltv: 75,
      liquidationThreshold: 80,
      address: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAMDR4",
    },
  ],
  STELLAR_NETWORK: "testnet",
  SOROBAN_RPC_URL: "https://soroban-testnet.stellar.org",
  REFRESH_INTERVAL_MS: 30_000,
}));

vi.mock("@/lib/contract-call", () => ({
  readContract: (...args: unknown[]) => mockReadContract(...args),
  invokeContract: (...args: unknown[]) => mockInvokeContract(...args),
}));

vi.mock("@/hooks/useWallet", () => ({
  useWallet: () => ({
    address: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
    isConnected: true,
    isConnecting: false,
    connect: vi.fn(),
    disconnect: vi.fn(),
    signTransaction: mockSignTransaction,
  }),
}));

import { useDeposit, useHealthFactor, usePoolMarkets } from "@/hooks/useLendingPool";

function createWrapper() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
    );
  };
}

describe("useLendingPool hooks", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("useHealthFactor fetches health factor, collateral, and debt", async () => {
    mockReadContract.mockImplementation(async ({ method }: { method: string }) => {
      if (method === "get_health_factor") return { isOk: true, value: 1500000000000000000n };
      if (method === "get_total_collateral_usd") return { isOk: true, value: 100000000000000000000n };
      if (method === "get_total_debt_usd") return { isOk: true, value: 40000000000000000000n };
      return { isOk: false, value: undefined };
    });

    const { result } = renderHook(
      () => useHealthFactor("GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF"),
      { wrapper: createWrapper() }
    );

    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data).toEqual({
      healthFactor: 1500000000000000000n,
      totalCollateralUsd: 100000000000000000000n,
      totalDebtUsd: 40000000000000000000n,
    });
  });

  it("useDeposit parses amount and invokes deposit on LendingPool", async () => {
    mockInvokeContract.mockResolvedValue({ status: "SUCCESS" });

    const { result } = renderHook(() => useDeposit(), {
      wrapper: createWrapper(),
    });

    await result.current.mutateAsync({
      from: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
      asset: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAMDR4",
      amount: "10.5",
    });

    expect(mockInvokeContract).toHaveBeenCalledWith({
      contractId: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM",
      method: "deposit",
      args: [
        "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
        "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAMDR4",
        105000000n,
      ],
      source: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
      signTransaction: mockSignTransaction,
    });
  });

  it("useDeposit routes to deposit_in_pool when poolId > 0", async () => {
    mockInvokeContract.mockResolvedValue({ status: "SUCCESS" });

    const { result } = renderHook(() => useDeposit(), {
      wrapper: createWrapper(),
    });

    await result.current.mutateAsync({
      from: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
      asset: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAMDR4",
      amount: "2",
      poolId: 1,
    });

    expect(mockInvokeContract).toHaveBeenCalledWith({
      contractId: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM",
      method: "deposit_in_pool",
      args: [
        1,
        "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
        "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAMDR4",
        20000000n,
      ],
      source: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
      signTransaction: mockSignTransaction,
    });
  });

  it("usePoolMarkets reads live pool asset totals", async () => {
    mockReadContract.mockResolvedValue({
      isOk: true,
      value: [50000000n, 10000000n],
    });

    const { result } = renderHook(() => usePoolMarkets(0), {
      wrapper: createWrapper(),
    });

    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data?.[0].totalDeposits).toBe(50000000n);
    expect(result.current.data?.[0].totalBorrows).toBe(10000000n);
  });
});
