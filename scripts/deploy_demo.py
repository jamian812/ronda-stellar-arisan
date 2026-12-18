#!/usr/bin/env python3
"""Deploy Ronda to Stellar testnet and play a full 3-member arisan.

Used because the stellar CLI cannot reach the testnet RPC through this
server's egress proxy; the Python SDK can. On a normal machine,
scripts/demo.sh does the same thing with the CLI.

Reads the three testnet identities created by `stellar keys generate`
from ~/.config/stellar/identity/. Testnet only — never point this at
mainnet keys.
"""
import json
import os
import re
import sys
import time
from pathlib import Path

from stellar_sdk import Address, Keypair, Network, SorobanServer, TransactionBuilder, scval
from stellar_sdk.client.requests_client import RequestsClient
from stellar_sdk.soroban_rpc import GetTransactionStatus

RPC_URL = "https://soroban-testnet.stellar.org"
PASSPHRASE = Network.TESTNET_NETWORK_PASSPHRASE
# Native XLM Stellar Asset Contract on testnet (deterministic).
XLM_SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC"
CONTRIBUTION = 100_000_000  # 10 XLM in stroops

server = SorobanServer(
    RPC_URL, client=RequestsClient(request_timeout=60, post_timeout=120, num_retries=5)
)


def load_keypair(name: str) -> Keypair:
    path = Path.home() / ".config/stellar/identity" / f"{name}.toml"
    text = path.read_text()
    m = re.search(r'secret_key\s*=\s*"([^"]+)"', text)
    if m:
        return Keypair.from_secret(m.group(1))
    phrase = re.search(r'seed_phrase\s*=\s*"([^"]+)"', text).group(1)
    return Keypair.from_mnemonic_phrase(phrase)


def submit(tx, signer: Keypair):
    tx.sign(signer)
    resp = server.send_transaction(tx)
    if resp.status.name == "ERROR":
        raise RuntimeError(f"send failed: {resp.error_result_xdr}")
    for _ in range(60):
        got = server.get_transaction(resp.hash)
        if got.status == GetTransactionStatus.SUCCESS:
            return resp.hash, got
        if got.status == GetTransactionStatus.FAILED:
            raise RuntimeError(f"tx {resp.hash} failed: {got.result_xdr}")
        time.sleep(2)
    raise RuntimeError(f"tx {resp.hash} not confirmed in time")


def builder(source: Keypair) -> TransactionBuilder:
    account = server.load_account(source.public_key)
    return TransactionBuilder(account, PASSPHRASE, base_fee=100_000).set_timeout(120)


def return_value(got):
    from stellar_sdk.xdr import TransactionMeta

    meta = TransactionMeta.from_xdr(got.result_meta_xdr)
    body = meta.v4 or meta.v3
    return body.soroban_meta.return_value


def invoke(contract_id, fn, args, signer):
    tx = (
        builder(signer)
        .append_invoke_contract_function_op(contract_id, fn, args)
        .build()
    )
    tx = server.prepare_transaction(tx)
    return submit(tx, signer)


def main() -> int:
    wasm_path = Path(__file__).parent.parent / "target/wasm32v1-none/release/ronda.wasm"
    a, b, c = (load_keypair(n) for n in ("ronda-a", "ronda-b", "ronda-c"))
    print("Members:", a.public_key, b.public_key, c.public_key)

    # 1. Upload WASM.
    tx = builder(a).append_upload_contract_wasm_op(wasm_path.read_bytes()).build()
    tx = server.prepare_transaction(tx)
    upload_hash, got = submit(tx, a)
    wasm_hash = return_value(got).bytes.sc_bytes
    print("WASM uploaded, tx", upload_hash, "hash", wasm_hash.hex())

    # 2. Create contract instance.
    tx = (
        builder(a)
        .append_create_contract_op(wasm_id=wasm_hash, address=a.public_key, salt=os.urandom(32))
        .build()
    )
    tx = server.prepare_transaction(tx)
    create_hash, got = submit(tx, a)
    contract_id = Address.from_xdr_sc_address(return_value(got).address).address
    print("Contract deployed:", contract_id, "tx", create_hash)

    # 3. Initialize with native XLM SAC.
    h, _ = invoke(contract_id, "initialize", [scval.to_address(XLM_SAC)], a)
    print("Initialized, tx", h)
    init_hash = h

    # 4. Create a 3-member circle, 10 XLM per round.
    members = scval.to_vec([scval.to_address(k.public_key) for k in (a, b, c)])
    h, got = invoke(
        contract_id,
        "create_circle",
        [
            scval.to_address(a.public_key),
            scval.to_string("Arisan Demo"),
            members,
            scval.to_int128(CONTRIBUTION),
        ],
        a,
    )
    circle_id = return_value(got).u64.uint64
    print("Circle created, id", circle_id, "tx", h)

    # 5. Play all three rounds.
    txs = {
        "upload": upload_hash,
        "deploy": create_hash,
        "initialize": init_hash,
        "create_circle": h,
        "contributions": [],
    }
    for rnd in range(3):
        for kp in (a, b, c):
            h, _ = invoke(
                contract_id,
                "contribute",
                [scval.to_uint64(circle_id), scval.to_address(kp.public_key)],
                kp,
            )
            txs["contributions"].append(h)
            print(f"Round {rnd + 1}: {kp.public_key[:8]}… contributed, tx {h}")

    result = {
        "network": "testnet",
        "contract_id": contract_id,
        "circle_id": circle_id,
        "members": [k.public_key for k in (a, b, c)],
        "contribution_stroops": CONTRIBUTION,
        "txs": txs,
    }
    out = Path(__file__).parent.parent / "deployment.json"
    out.write_text(json.dumps(result, indent=2))
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
