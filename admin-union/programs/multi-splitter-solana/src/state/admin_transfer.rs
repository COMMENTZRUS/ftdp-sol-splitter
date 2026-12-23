use anchor_lang::prelude::*;

pub const PENDING_ADMIN_SEED: &[u8] = b"pending_admin";

/// Companion PDA storing a proposed two-step ownership handoff target for `SplitterInfo`
/// without altering the existing Mainnet `SplitterInfo` Borsh layout.
#[account]
#[derive(Default)]
pub struct PendingAdmin {
    pub splitter: Pubkey,
    pub proposed_by: Pubkey,
    pub pending_admin: Pubkey,
    pub bump: u8,
}

impl PendingAdmin {
    pub const SPACE: usize = 8 + 32 + 32 + 32 + 1;
}
