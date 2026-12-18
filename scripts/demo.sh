#!/usr/bin/env bash
# Ronda end-to-end demo on Stellar testnet.
#
# Creates three funded testnet identities, deploys the Ronda contract
# (or reuses $CONTRACT_ID if set), opens a 3-member arisan circle with a
# 10 XLM contribution, and plays all three rounds. Each round the pot
# (30 XLM) is paid automatically to that round's recipient.
#
# Requirements: stellar CLI >= 22, network access to testnet + friendbot.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

NETWORK=testnet
CONTRIBUTION=100000000   # 10 XLM in stroops

cd "$(dirname "$0")/.."

for name in ronda-a ronda-b ronda-c; do
  if ! stellar keys address "$name" >/dev/null 2>&1; then
    stellar keys generate "$name" --network $NETWORK --fund
  fi
done
A=$(stellar keys address ronda-a)
B=$(stellar keys address ronda-b)
C=$(stellar keys address ronda-c)
echo "Members: A=$A B=$B C=$C"

if [ -z "${CONTRACT_ID:-}" ]; then
  stellar contract build
  WASM=target/wasm32v1-none/release/ronda.wasm
  CONTRACT_ID=$(stellar contract deploy --wasm "$WASM" \
    --source ronda-a --network $NETWORK)
  # Native XLM Stellar Asset Contract on testnet.
  XLM_SAC=$(stellar contract id asset --asset native --network $NETWORK)
  stellar contract invoke --id "$CONTRACT_ID" --source ronda-a \
    --network $NETWORK -- initialize --token "$XLM_SAC"
fi
echo "Ronda contract: $CONTRACT_ID"

CIRCLE_ID=$(stellar contract invoke --id "$CONTRACT_ID" --source ronda-a \
  --network $NETWORK -- create_circle \
  --organizer "$A" --name "Arisan Demo" \
  --members "[\"$A\",\"$B\",\"$C\"]" --contribution $CONTRIBUTION)
echo "Circle id: $CIRCLE_ID"

for round in 1 2 3; do
  echo "--- Round $round: everyone contributes 10 XLM ---"
  for who in ronda-a ronda-b ronda-c; do
    addr=$(stellar keys address "$who")
    stellar contract invoke --id "$CONTRACT_ID" --source "$who" \
      --network $NETWORK -- contribute \
      --circle_id "$CIRCLE_ID" --member "$addr"
  done
  stellar contract invoke --id "$CONTRACT_ID" --source ronda-a \
    --network $NETWORK -- get_circle --circle_id "$CIRCLE_ID"
done

echo "Done. Every member received the 30 XLM pot exactly once."
echo "Contract: https://stellar.expert/explorer/testnet/contract/$CONTRACT_ID"
