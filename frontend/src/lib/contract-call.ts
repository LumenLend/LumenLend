import {
  Account,
  Address,
  Operation,
  Transaction,
  TransactionBuilder,
  TimeoutInfinite,
  nativeToScVal,
  scValToNative,
  xdr,
} from "@stellar/stellar-sdk";
import { SorobanRpc } from "@stellar/stellar-sdk";
import {
  rpcServer,
  getNetworkPassphrase,
  sendSignedTransaction,
  SubmitTransactionResult,
} from "@/lib/stellar";

export interface ContractCallResult {
  isOk: boolean;
  value: unknown;
}

function toScVal(arg: unknown): xdr.ScVal {
  if (typeof arg === "bigint") {
    return nativeToScVal(arg, { type: "i128" });
  }
  if (typeof arg === "number" && Number.isInteger(arg) && arg >= 0) {
    return nativeToScVal(arg, { type: "u32" });
  }
  if (
    typeof arg === "string" &&
    arg.length === 56 &&
    (arg.startsWith("G") || arg.startsWith("C"))
  ) {
    return Address.fromString(arg).toScVal();
  }
  return nativeToScVal(arg);
}

function buildInvokeTx(
  contractId: string,
  method: string,
  args: unknown[],
  sourceAccount: Account
): Transaction {
  const scAddr = Address.fromString(contractId).toScVal().address();

  const invokeArgs = new xdr.InvokeContractArgs({
    contractAddress: scAddr,
    functionName: method,
    args: args.map(toScVal),
  });

  const hostFunction = xdr.HostFunction.hostFunctionTypeInvokeContract(
    invokeArgs
  );

  const operation = Operation.invokeHostFunction({
    func: hostFunction,
    auth: [],
  });

  return new TransactionBuilder(sourceAccount, {
    fee: "100",
    networkPassphrase: getNetworkPassphrase(),
  })
    .addOperation(operation)
    .setTimeout(TimeoutInfinite)
    .build();
}

export async function readContract({
  contractId,
  method,
  args = [],
  source = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
}: {
  contractId: string;
  method: string;
  args?: unknown[];
  source?: string;
}): Promise<ContractCallResult> {
  if (!contractId) {
    return { isOk: false, value: undefined };
  }

  try {
    const tx = buildInvokeTx(contractId, method, args, new Account(source, "0"));
    const simulation = await rpcServer.simulateTransaction(tx);

    if (SorobanRpc.Api.isSimulationError(simulation)) {
      return { isOk: false, value: undefined };
    }

    const retval = simulation.result?.retval;
    if (!retval) {
      return { isOk: false, value: undefined };
    }

    return { isOk: true, value: scValToNative(retval) };
  } catch {
    return { isOk: false, value: undefined };
  }
}

export async function invokeContract({
  contractId,
  method,
  args = [],
  source,
  signTransaction,
}: {
  contractId: string;
  method: string;
  args?: unknown[];
  source: string;
  signTransaction: (xdr: string, publicKeys: string[]) => Promise<string>;
}): Promise<SubmitTransactionResult> {
  if (!contractId) {
    throw new Error("Contract ID is not configured");
  }
  if (!source) {
    throw new Error("Wallet address is required");
  }

  const account = await rpcServer.getAccount(source);
  const tx = buildInvokeTx(contractId, method, args, account);
  const prepared = await rpcServer.prepareTransaction(tx);
  const signedXdr = await signTransaction(prepared.toXDR(), [source]);
  const result = await sendSignedTransaction(signedXdr);

  if (result.status === "FAILED") {
    throw new Error(`Contract call '${method}' failed`);
  }

  return result;
}
