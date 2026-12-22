#!/usr/bin/env bash
#
# Optional, destructive-to-testnet integration smoke test for the full vault
# deployment and subscription lifecycle.
#
# Run with RUN_STELLAR_TESTNET_INTEGRATION=1 to explicitly enable network
# transactions. Each invocation creates fresh testnet identities and deploys a
# fresh contract; generated identities remain in the local Stellar CLI keystore.

set -euo pipefail

case "${RUN_STELLAR_TESTNET_INTEGRATION:-0}" in
    1) ;;
    0)
        echo "Skipping testnet integration; set RUN_STELLAR_TESTNET_INTEGRATION=1 to enable."
        exit 0
        ;;
    *)
        echo "Error: RUN_STELLAR_TESTNET_INTEGRATION must be 0 or 1." >&2
        exit 2
        ;;
esac

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
NETWORK_NAME="${STELLAR_TESTNET_NETWORK:-testnet}"
RPC_URL="${STELLAR_TESTNET_RPC_URL:-https://soroban-testnet.stellar.org}"
NETWORK_PASSPHRASE="Test SDF Network ; September 2015"
FRIENDBOT_URL="${STELLAR_TESTNET_FRIENDBOT_URL:-https://friendbot.stellar.org}"

if [ -n "${STELLAR_CLI:-}" ]; then
    CLI="$STELLAR_CLI"
elif command -v stellar >/dev/null 2>&1; then
    CLI="$(command -v stellar)"
elif command -v soroban >/dev/null 2>&1; then
    CLI="$(command -v soroban)"
else
    echo "Error: install the Stellar/Soroban CLI or set STELLAR_CLI." >&2
    exit 1
fi

for command_name in cargo curl grep sed; do
    if ! command -v "$command_name" >/dev/null 2>&1; then
        echo "Error: required command '$command_name' is not installed." >&2
        exit 1
    fi
done

if ! "$CLI" --version >/dev/null 2>&1; then
    echo "Error: Stellar CLI '$CLI' could not be run." >&2
    exit 1
fi

if ! "$CLI" network ls 2>/dev/null | grep -qF "$NETWORK_NAME"; then
    "$CLI" network add "$NETWORK_NAME" \
        --rpc-url "$RPC_URL" \
        --network-passphrase "$NETWORK_PASSPHRASE"
fi

RUN_ID="$(date -u +%Y%m%d%H%M%S)-$$"
ADMIN_IDENTITY="vault-testnet-admin-$RUN_ID"
SUBSCRIBER_IDENTITY="vault-testnet-subscriber-$RUN_ID"
MERCHANT_IDENTITY="vault-testnet-merchant-$RUN_ID"

new_funded_identity() {
    local identity="$1"
    local address
    "$CLI" keys generate "$identity" --network "$NETWORK_NAME" >/dev/null
    address="$("$CLI" keys address "$identity")"
    curl -fsS "${FRIENDBOT_URL}?addr=${address}" >/dev/null
    printf '%s\n' "$address"
}

echo "Creating fresh testnet identities and funding them with Friendbot..."
ADMIN_ADDRESS="$(new_funded_identity "$ADMIN_IDENTITY")"
SUBSCRIBER_ADDRESS="$(new_funded_identity "$SUBSCRIBER_IDENTITY")"
MERCHANT_ADDRESS="$(new_funded_identity "$MERCHANT_IDENTITY")"

echo "Building the contract WASM..."
cargo build \
    --manifest-path "$ROOT_DIR/Cargo.toml" \
    --package subscription_vault \
    --release \
    --target wasm32-unknown-unknown
WASM_PATH="$ROOT_DIR/target/wasm32-unknown-unknown/release/subscription_vault.wasm"
if [ ! -f "$WASM_PATH" ]; then
    echo "Error: expected WASM artifact was not produced: $WASM_PATH" >&2
    exit 1
fi

echo "Resolving the testnet native-asset contract..."
TOKEN_OUTPUT="$("$CLI" contract id asset --asset native --network "$NETWORK_NAME")"
TOKEN_ADDRESS="$(printf '%s\n' "$TOKEN_OUTPUT" | grep -oE 'C[A-Z0-9]{55}' | head -n 1)"
if [ -z "$TOKEN_ADDRESS" ]; then
    echo "Error: could not read the native-asset contract address from the CLI output." >&2
    printf '%s\n' "$TOKEN_OUTPUT" >&2
    exit 1
fi

echo "Installing WASM and deploying a fresh subscription vault..."
WASM_HASH="$("$CLI" contract install \
    --network "$NETWORK_NAME" \
    --source "$ADMIN_IDENTITY" \
    --wasm "$WASM_PATH" | tail -n 1 | tr -d '\r')"
if [ -z "$WASM_HASH" ]; then
    echo "Error: contract WASM installation returned no hash." >&2
    exit 1
fi
DEPLOY_OUTPUT="$("$CLI" contract deploy \
    --network "$NETWORK_NAME" \
    --source "$ADMIN_IDENTITY" \
    --wasm-hash "$WASM_HASH")"
CONTRACT_ID="$(printf '%s\n' "$DEPLOY_OUTPUT" | grep -oE 'C[A-Z0-9]{55}' | head -n 1)"
if [ -z "$CONTRACT_ID" ]; then
    echo "Error: could not read the deployed contract address from the CLI output." >&2
    printf '%s\n' "$DEPLOY_OUTPUT" >&2
    exit 1
fi

invoke() {
    local source="$1"
    shift
    "$CLI" contract invoke \
        --network "$NETWORK_NAME" \
        --source "$source" \
        --id "$CONTRACT_ID" \
        -- "$@"
}

echo "Initializing vault and executing subscription lifecycle..."
invoke "$ADMIN_IDENTITY" init \
    --token "$TOKEN_ADDRESS" \
    --token_decimals 7 \
    --admin "$ADMIN_ADDRESS" \
    --min_topup 1000000 \
    --grace_period 86400

CREATE_OUTPUT="$(invoke "$SUBSCRIBER_IDENTITY" create_subscription \
    --subscriber "$SUBSCRIBER_ADDRESS" \
    --merchant "$MERCHANT_ADDRESS" \
    --amount 1000000 \
    --interval_seconds 60 \
    --usage_enabled false \
    --proration_enabled false)"
SUBSCRIPTION_ID="$(printf '%s\n' "$CREATE_OUTPUT" | grep -oE '[0-9]+' | head -n 1)"
if [ -z "$SUBSCRIPTION_ID" ]; then
    echo "Error: subscription creation returned no subscription ID." >&2
    printf '%s\n' "$CREATE_OUTPUT" >&2
    exit 1
fi

invoke "$SUBSCRIBER_IDENTITY" deposit_funds \
    --subscription_id "$SUBSCRIPTION_ID" \
    --amount 5000000
invoke "$SUBSCRIBER_IDENTITY" get_subscription \
    --subscription_id "$SUBSCRIPTION_ID" >/dev/null

# The contract enforces a 60-second minimum interval. Wait beyond it to verify
# the scheduled charge path against actual testnet ledger timestamps.
sleep 65
invoke "$ADMIN_IDENTITY" charge_subscription \
    --subscription_id "$SUBSCRIPTION_ID" >/dev/null

# Also exercise the immediate merchant-authorized charge path.
invoke "$MERCHANT_IDENTITY" charge_one_off \
    --subscription_id "$SUBSCRIPTION_ID" \
    --merchant "$MERCHANT_ADDRESS" \
    --amount 100000
BALANCE_OUTPUT="$(invoke "$MERCHANT_IDENTITY" get_merchant_balance \
    --merchant "$MERCHANT_ADDRESS")"
MERCHANT_BALANCE="$(printf '%s\n' "$BALANCE_OUTPUT" | grep -oE '[0-9]+' | tail -n 1)"
if [ -z "$MERCHANT_BALANCE" ] || [ "$MERCHANT_BALANCE" -le 0 ]; then
    echo "Error: charges produced no readable merchant balance." >&2
    printf '%s\n' "$BALANCE_OUTPUT" >&2
    exit 1
fi
invoke "$MERCHANT_IDENTITY" withdraw_merchant_funds \
    --merchant "$MERCHANT_ADDRESS" \
    --amount "$MERCHANT_BALANCE"
invoke "$SUBSCRIBER_IDENTITY" cancel_subscription \
    --subscription_id "$SUBSCRIPTION_ID" \
    --authorizer "$SUBSCRIBER_ADDRESS"

echo "Testnet integration passed."
echo "Contract: $CONTRACT_ID"
echo "Subscription: $SUBSCRIPTION_ID"
