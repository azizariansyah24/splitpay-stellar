# SplitPay Stellar

**One payment link for the whole team — the contract splits it automatically.**

Built for [Stellar Hacks: Full Orbit](https://dorahacks.io/hackathon/stellar-hacks-full-orbit/detail)
(Dec 2026). Live on **Stellar testnet**.

## The problem

Creator teams, warung cooperatives, bands, and open-source projects in
Indonesia split revenue by hand: one person receives the money, screenshots
the transfer, and manually forwards everyone else's share. It is slow,
error-prone, and requires trusting whoever holds the funds.

## The solution

SplitPay is a Soroban smart contract configured once with 2–5 recipients and
their percentage shares. Anyone can pay through a shareable **payment
link/QR**; the contract forwards each share to its recipient **in the same
transaction**. No custodian, no spreadsheet, and every split is verifiable
on-chain.

Demo split: **creator 70% · editor 20% · platform 10%**.

## Live testnet deployment

| | |
|---|---|
| Contract ID | `CCAPJVZH374J62QU4KFHV3YE7OW4TNKQXAEUO6IV5EGWPJ6S7E55PFGY` |
| Explorer | https://stellar.expert/explorer/testnet/contract/CCAPJVZH374J62QU4KFHV3YE7OW4TNKQXAEUO6IV5EGWPJ6S7E55PFGY |
| Proof payment (100 XLM → 70/20/10) | https://stellar.expert/explorer/testnet/tx/c7e57c95b0154f7f84bc45045f3e55d5faba66dd0eff85e4f60556c113a6a193 |
| Token | Native XLM (Stellar Asset Contract `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`) |

Full addresses are in [`deployment.json`](deployment.json).

## Run it yourself (5 minutes, all free testnet)

Prerequisites: Rust (with the `wasm32v1-none` target) and Node.js 20+.

```bash
# 1. Contract tests (split math, remainder handling, invalid-split rejection)
cargo test

# 2. Build the contract WASM
rustup target add wasm32v1-none
cargo build --release --target wasm32v1-none

# 3. Deploy your own instance to testnet (friendbot funds everything)
npm install
npm run deploy     # writes deployment.json + .env.local (testnet secrets)

# 4. Prove it: payer sends 100 XLM, watch 70/20/10 land
npm run demo

# 5. Frontend: payment link + QR + live split/stats read from the contract
npm run serve      # http://localhost:3000
```

The frontend reads the split and stats directly from the contract via
Soroban RPC simulation (no backend), generates a shareable payment link/QR
with the amount pre-filled, and can submit a real testnet `pay()` transaction.

## How the contract works

`contracts/splitpay/src/lib.rs` (~150 lines of Rust):

- `initialize(admin, token, recipients)` — one-time setup; shares are basis
  points and must sum to exactly 10,000, 2–5 recipients.
- `pay(from, amount)` — pulls the token from the payer and forwards every
  share atomically; the rounding remainder goes to the first recipient so
  no stroop is ever stranded.
- `update_split(recipients)` — admin-only, e.g. when a new editor joins.
- `get_split()` / `stats()` — public views for the dashboard.

## Roadmap

- Freighter wallet connect instead of pasted testnet keys
- Multiple payment links per contract (per product/campaign) with memos
- USDC support and IDR off-ramp partners for Indonesian creators
- Mainnet deployment with audited, upgradeable contract

## License

MIT
