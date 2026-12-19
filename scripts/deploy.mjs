// Deploy SplitPay to Stellar testnet and initialize a 70/20/10 split.
// Everything is free: accounts are funded by friendbot, XLM is testnet-only.
// Usage: npm install && npm run deploy
// Writes deployment.json with the contract ID and demo account public keys.
// Secret keys are written to .env.local (gitignored) — testnet only, never
// reuse them anywhere else.
import {
  Keypair, Networks, TransactionBuilder, Operation, Asset, Address,
  nativeToScVal, scValToNative, rpc, Horizon,
} from "@stellar/stellar-sdk";
import { readFileSync, writeFileSync, existsSync } from "node:fs";

const RPC_URL = "https://soroban-testnet.stellar.org";
const HORIZON_URL = "https://horizon-testnet.stellar.org";
const PASSPHRASE = Networks.TESTNET;
const server = new rpc.Server(RPC_URL);
const horizon = new Horizon.Server(HORIZON_URL);

async function fund(kp) {
  const res = await fetch(`https://friendbot.stellar.org/?addr=${kp.publicKey()}`);
  if (!res.ok) throw new Error(`friendbot failed for ${kp.publicKey()}: ${res.status}`);
}

async function submit(tx, signer) {
  tx.sign(signer);
  let res = await server.sendTransaction(tx);
  if (res.status === "ERROR") throw new Error(JSON.stringify(res, null, 2));
  for (let i = 0; i < 30; i++) {
    const got = await server.getTransaction(res.hash);
    if (got.status === "SUCCESS") return got;
    if (got.status === "FAILED") throw new Error(`tx failed: ${res.hash}`);
    await new Promise((r) => setTimeout(r, 2000));
  }
  throw new Error(`tx not confirmed: ${res.hash}`);
}

async function buildTx(sourceKp, op) {
  const account = await server.getAccount(sourceKp.publicKey());
  const tx = new TransactionBuilder(account, {
    fee: "1000000",
    networkPassphrase: PASSPHRASE,
  }).addOperation(op).setTimeout(120).build();
  return server.prepareTransaction(tx);
}

const wasmPath = new URL(
  "../target/wasm32v1-none/release/splitpay.wasm", import.meta.url).pathname;
if (!existsSync(wasmPath)) {
  console.error("WASM not found. Build first:\n  cargo build --release --target wasm32v1-none");
  process.exit(1);
}
const wasm = readFileSync(wasmPath);

// Demo accounts: admin/deployer, creator 70%, editor 20%, platform 10%, payer.
const admin = Keypair.random();
const creator = Keypair.random();
const editor = Keypair.random();
const platform = Keypair.random();
const payer = Keypair.random();
console.log("Funding demo accounts via friendbot…");
await Promise.all([admin, creator, editor, platform, payer].map(fund));

// 1) Upload WASM
console.log("Uploading contract WASM…");
let tx = await buildTx(admin, Operation.uploadContractWasm({ wasm }));
let result = await submit(tx, admin);
const wasmHash = Buffer.from(scValToNative(result.returnValue)).toString("hex");
console.log("WASM hash:", wasmHash);

// 2) Create contract instance
console.log("Creating contract instance…");
tx = await buildTx(admin, Operation.createCustomContract({
  address: new Address(admin.publicKey()),
  wasmHash: Buffer.from(wasmHash, "hex"),
  salt: Buffer.alloc(32, 7),
}));
result = await submit(tx, admin);
const contractId = Address.fromScVal(result.returnValue).toString();
console.log("Contract ID:", contractId);

// Native XLM Stellar Asset Contract on testnet
const xlmSac = Asset.native().contractId(PASSPHRASE);
console.log("XLM SAC:", xlmSac);

// 3) Initialize 70/20/10 split
const recipient = (kp, bps) => nativeToScVal(
  { address: kp.publicKey(), bps },
  { type: { address: ["symbol", "address"], bps: ["symbol", "u32"] } },
);
console.log("Initializing split 70/20/10…");
tx = await buildTx(admin, Operation.invokeContractFunction({
  contract: contractId,
  function: "initialize",
  args: [
    new Address(admin.publicKey()).toScVal(),
    new Address(xlmSac).toScVal(),
    nativeToScVal(
      [recipient(creator, 7000), recipient(editor, 2000), recipient(platform, 1000)],
      { type: "vec" }),
  ],
}));
await submit(tx, admin);
console.log("Initialized.");

const deployment = {
  network: "testnet",
  contractId,
  xlmSac,
  wasmHash,
  admin: admin.publicKey(),
  split: [
    { role: "creator", address: creator.publicKey(), bps: 7000 },
    { role: "editor", address: editor.publicKey(), bps: 2000 },
    { role: "platform", address: platform.publicKey(), bps: 1000 },
  ],
  payer: payer.publicKey(),
  explorer: `https://stellar.expert/explorer/testnet/contract/${contractId}`,
};
writeFileSync(new URL("../deployment.json", import.meta.url), JSON.stringify(deployment, null, 2));
writeFileSync(new URL("../.env.local", import.meta.url),
  [admin, creator, editor, platform, payer]
    .map((kp, i) => `${["ADMIN", "CREATOR", "EDITOR", "PLATFORM", "PAYER"][i]}_SECRET=${kp.secret()}`)
    .join("\n") + "\n");
console.log("\nWrote deployment.json and .env.local (testnet secrets, gitignored).");
console.log("Next: npm run demo   # payer sends 100 XLM, watch it split 70/20/10");
