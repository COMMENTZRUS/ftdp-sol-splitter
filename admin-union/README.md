# FTDP Solana Admin-Controlled Constant-Time Splitter (`admin-union` v2)

Dual-licensed **MIT OR Apache-2.0** (Fair Trade Data Protocol / Constant-Time MultiSplitter, pinned to Anchor `0.30.1`).

Splits incoming USDC / SPL tokens (and legacy SOL) among **unlimited shareholders in constant time (O(1))** with admin-controlled contribution weights while preserving exact existing Mainnet account layouts (`SplitterInfo`, `UserInfo`, `TokenStats`, `BalanceInfo`).

## Instructions

- Core: `initialize`, `add_user`, `modify_shares`, `withdraw`, `transfer_ownership`, `release_unallocated`
- v2 Clean-Room Upgrades (via companion PDAs — zero breaking layout changes):
  - `propose_admin` / `accept_admin` (`PendingAdmin` PDA seeded by `["pending_admin", splitter_info]`)
  - `set_beneficiary` (`UserBeneficiary` PDA seeded by `["beneficiary", splitter_info, user]`; optional override verified in `withdraw`)
  - `sweep_unallocated` (owner-gated sweep of parked `unallocated` funds preserving `total_received = balance + total_withdrawn`)
