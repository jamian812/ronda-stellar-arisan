# Ronda — Arisan, on-chain 🌀

**Rotating savings circles (arisan) escrowed by a Soroban contract on Stellar.**

Across Southeast Asia, hundreds of millions of people save through *arisan*
(also *hui*, *paluwagan*, *tanda*): a fixed group contributes the same amount
every round, and each round the whole pot goes to one member, rotating until
everyone has received it once. It is how neighborhood groups, office teams,
and extended families fund school fees, weddings, and small businesses —
without a bank.

The weak point is trust. The pot sits with an organizer, the ledger is a
notebook or a chat thread, and "who already paid?" is a recurring argument.

**Ronda replaces the organizer and the notebook with a contract:**

- A circle is created with a fixed member list (in payout order) and a fixed
  contribution. There are exactly as many rounds as members.
- Every round, each member contributes into contract escrow. Double payments
  and non-member payments are rejected on-chain.
- The moment the last member of a round contributes, the full pot is paid
  out automatically to that round's recipient — in the same transaction.
- The organizer has **no special powers**: nobody can touch escrowed funds,
  change the order, or skip a round.
- Token-agnostic: initialized once with any SEP-41 token. The testnet demo
  uses native XLM; production would use a stablecoin SAC (USDC/EURC/PYUSD)
  so contributions keep a stable value — exactly what real arisan groups need.

## Deployed on Stellar testnet

- Contract: `CDPIQR4C5WGRFGW4PU6VNQHHLQ5OFS2ZVGJUJZ5EXF2PJOMZ4HEJR63W`
- Explorer: https://stellar.expert/explorer/testnet/contract/CDPIQR4C5WGRFGW4PU6VNQHHLQ5OFS2ZVGJUJZ5EXF2PJOMZ4HEJR63W
- A full 3-member circle (10 XLM/round, 30 XLM pot) was played end-to-end;
  see `deployment.json` for member addresses and every transaction hash.

## How to run

Prerequisites: Rust + `wasm32v1-none` target, [Stellar CLI](https://developers.stellar.org/docs/tools/cli).

```bash
# 1. Unit tests (6 tests: full rotation, escrow, double-pay, non-member,
#    finished circle, invalid circle configs)
cargo test

# 2. Build the contract
stellar contract build

# 3. End-to-end demo on testnet: creates + funds 3 identities, deploys,
#    opens a 3-member circle and plays all 3 rounds
./scripts/demo.sh
```

`frontend/index.html` is a static read-only page that loads a circle's live
state from testnet RPC — open it in any browser, no build step.

## Contract API

| Function | Description |
|---|---|
| `initialize(token)` | One-time setup with the SEP-41 token circles escrow |
| `create_circle(organizer, name, members, contribution) -> u64` | New circle; `members` is the payout order |
| `contribute(circle_id, member)` | Pay this round's contribution; last payer triggers pot payout |
| `get_circle(circle_id) -> Circle` | Full circle state |
| `circle_count() -> u64` | Circles ever created |
| `has_paid(circle_id, round, member) -> bool` | Contribution check |
| `token_id() -> Address` | Escrowed token |

Events: `CircleCreated`, `Contributed`, `PotPaidOut` — enough for an indexer
or a WhatsApp/Telegram bot to notify the group ("Sari just paid, 2 of 3 in").

## What's honest / unfinished

- The frontend is **read-only**; contributing happens via the CLI demo script.
  A wallet-connected flow (Freighter/Varial) is the obvious next step.
- No late-payment penalties or member removal yet — real groups need a grace
  rule, and that is a social-design question we deliberately left out of v1.
- Payout order is fixed at creation (no bidding/auction variant yet, which
  some arisan traditions use).

## Why Stellar

Arisan is a payments habit, and Stellar is a payments network: 5-second
finality, sub-cent fees, and stablecoins (USDC, EURC, PYUSD) that map directly
to "everyone puts in the same amount every month." Soroban escrow removes the
one thing that breaks real circles — having to trust whoever holds the pot.

Built for **Stellar Hacks: Full Orbit** (Dec 2026).
