// Demo: payer sends 100 testnet XLM through SplitPay; verify 70/20/10 landed.
// Usage: npm run demo   (after npm run deploy)
import {
  Keypair, Networks, TransactionBuilder, Operation, Address,
  nativeToScVal, rpc, Horizon, scValToNative,
} from "@stellar/stellar-sdk";
import { readFileSync } from "node:fs";

const PASSPHRASE = Networks.TESTNET;
const server = new rpc.Server("https://soroban-testnet.stellar.org");
const horizon = new Horizon.Server("https://horizon-testnet.stellar.org");

const deployment = JSON.parse(readFileSync(new URL("../deployment.json", import.meta.url)));
const env = Object.fromEntries(
  readFileSync(new URL("../.env.local", import.meta.url), "utf8")
    .trim().split("\n").map((l) => l.split("=")));
const payer = Keypair.fromSecret(env.PAYER_SECRET);

async function xlmBalance(addr) {
  const acct = await horizon.loadAccount(addr);
  return Number(acct.balances.find((b) => b.asset_type === "native").balance);
}

const before = {};
for (const s of deployment.split) before[s.role] = await xlmBalance(s.address);
console.log("Balances before:", before);

const amount = 100n * 10_000_000n; // 100 XLM in stroops
const account = await server.getAccount(payer.publicKey());
let tx = new TransactionBuilder(account, { fee: "1000000", networkPassphrase: PASSPHRASE })
  .addOperation(Operation.invokeContractFunction({
    contract: deployment.contractId,
    function: "pay",
    args: [new Address(payer.publicKey()).toScVal(), nativeToScVal(amount, { type: "i128" })],
  }))
  .setTimeout(120).build();
tx = await server.prepareTransaction(tx);
tx.sign(payer);
const sent = await server.sendTransaction(tx);
console.log("pay tx:", sent.hash);
for (let i = 0; i < 30; i++) {
  const got = await server.getTransaction(sent.hash);
  if (got.status === "SUCCESS") break;
  if (got.status === "FAILED") throw new Error("pay tx failed");
  await new Promise((r) => setTimeout(r, 2000));
}
console.log(`Explorer: https://stellar.expert/explorer/testnet/tx/${sent.hash}`);

for (const s of deployment.split) {
  const after = await xlmBalance(s.address);
  console.log(`${s.role}: +${(after - before[s.role]).toFixed(7)} XLM (expected ${s.bps / 100})`);
}

// Read stats() back from the contract (simulation, no fee)
const simAccount = await server.getAccount(payer.publicKey());
const simTx = new TransactionBuilder(simAccount, { fee: "100", networkPassphrase: PASSPHRASE })
  .addOperation(Operation.invokeContractFunction({
    contract: deployment.contractId, function: "stats", args: [],
  }))
  .setTimeout(60).build();
const sim = await server.simulateTransaction(simTx);
const [total, count] = scValToNative(sim.result.retval);
console.log(`Contract stats: total split = ${Number(total) / 1e7} XLM across ${count} payment(s)`);
