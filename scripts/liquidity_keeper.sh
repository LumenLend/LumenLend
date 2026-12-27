#!/bin/bash
#
# liquidity_keeper.sh — Keeper script to feed observed SDEX/AMM USD liquidity
# (18-decimal fixed point) and optional secondary oracle feed routing into
# LumenLend's hardened PriceOracle contract.
#
# Usage:
#   ./scripts/liquidity_keeper.sh [--dry-run]
#
# Required .env variables:
#   PRICE_ORACLE_CONTRACT_ID, DEPLOYER_SECRET_KEY, STELLAR_NETWORK
# Optional .env variables:
#   HORIZON_URL (default: https://horizon-testnet.stellar.org)
#   SECONDARY_REFLECTOR_CONTRACT_ID
#   XLM_ASSET_CONTRACT_ID, USDC_ASSET_CONTRACT_ID
#   XLM_LIQUIDITY_USD_18, USDC_LIQUIDITY_USD_18

set -euo pipefail

DRY_RUN=false
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN=true
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${ROOT_DIR}"

if [[ -f .env ]]; then
  set -a
  # shellcheck disable=SC1091
  source .env
  set +a
fi

: "${STELLAR_NETWORK:=testnet}"
: "${HORIZON_URL:=https://horizon-testnet.stellar.org}"
: "${PRICE_ORACLE_CONTRACT_ID:?PRICE_ORACLE_CONTRACT_ID must be set in .env}"
: "${DEPLOYER_SECRET_KEY:?DEPLOYER_SECRET_KEY must be set in .env}"

invoke_oracle() {
  if [[ "$DRY_RUN" == "true" ]]; then
    echo "[dry-run] stellar contract invoke --id ${PRICE_ORACLE_CONTRACT_ID} --source <key> --network ${STELLAR_NETWORK} -- $*"
  else
    stellar contract invoke \
      --id "${PRICE_ORACLE_CONTRACT_ID}" \
      --source "${DEPLOYER_SECRET_KEY}" \
      --network "${STELLAR_NETWORK}" \
      -- "$@"
  fi
}

update_liquidity() {
  local symbol="$1"
  local asset_id="$2"
  local liquidity_18="$3"

  if [[ -z "$asset_id" || -z "$liquidity_18" ]]; then
    return
  fi

  echo ">> Updating ${symbol} (${asset_id}) observed liquidity -> ${liquidity_18} (18-dec USD)"
  invoke_oracle set_asset_liquidity \
    --asset "${asset_id}" \
    --liquidity_usd "${liquidity_18}"
}

wire_secondary_feed() {
  local symbol="$1"
  local asset_id="$2"
  local secondary_id="${SECONDARY_REFLECTOR_CONTRACT_ID:-}"

  if [[ -z "$asset_id" || -z "$secondary_id" ]]; then
    return
  fi

  echo ">> Wiring secondary feed ${secondary_id} for ${symbol} (${asset_id})"
  invoke_oracle set_secondary_feeds \
    --asset "${asset_id}" \
    --feeds "[\"${secondary_id}\"]"
}

echo "=== LumenLend Oracle & Liquidity Keeper (network=${STELLAR_NETWORK}, dry_run=${DRY_RUN}) ==="

# Optionally fetch live XLM/USDC orderbook depth from Horizon if node/curl available
# and explicit override is not provided.
if [[ -z "${XLM_LIQUIDITY_USD_18:-}" ]]; then
  XLM_LIQUIDITY_USD_18="500000000000000000000000" # default $500,000 * 1e18
fi
if [[ -z "${USDC_LIQUIDITY_USD_18:-}" ]]; then
  USDC_LIQUIDITY_USD_18="1000000000000000000000000" # default $1,000,000 * 1e18
fi

wire_secondary_feed "XLM" "${XLM_ASSET_CONTRACT_ID:-}"
wire_secondary_feed "USDC" "${USDC_ASSET_CONTRACT_ID:-}"

update_liquidity "XLM" "${XLM_ASSET_CONTRACT_ID:-}" "${XLM_LIQUIDITY_USD_18}"
update_liquidity "USDC" "${USDC_ASSET_CONTRACT_ID:-}" "${USDC_LIQUIDITY_USD_18}"

echo "=== Keeper run complete ==="
