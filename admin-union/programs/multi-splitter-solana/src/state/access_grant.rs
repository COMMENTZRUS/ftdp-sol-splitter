use anchor_lang::prelude::*;

pub const ACCESS_GRANT_SEED: &[u8] = b"access_grant";

pub const SCOPE_READ: u64 = 1 << 0;
pub const SCOPE_QUERY: u64 = 1 << 1;
pub const SCOPE_STREAM: u64 = 1 << 2;
pub const SCOPE_COMPUTE: u64 = 1 << 3;
pub const SCOPE_DECRYPT_ENVELOPE: u64 = 1 << 4;
pub const SCOPE_DELEGATE: u64 = 1 << 5;
pub const VALID_SCOPE_MASK: u64 =
    SCOPE_READ | SCOPE_QUERY | SCOPE_STREAM | SCOPE_COMPUTE | SCOPE_DECRYPT_ENVELOPE | SCOPE_DELEGATE;

/// Companion PDA storing an owner-attested off-chain USDC settlement permission receipt for a buyer
/// without altering any existing Mainnet account Borsh layouts.
#[account]
#[derive(Default)]
pub struct AccessGrant {
    pub splitter: Pubkey,
    pub buyer: Pubkey,
    pub scope_mask: u64,
    pub granted_at: i64,
    pub expires_at: i64,
    /// Owner-attested off-chain USDC settlement amount in 6-decimal base units (not verified by on-chain transfer CPI).
    pub paid_usdc_base_units: u64,
    pub revoked: bool,
    pub nonce: u64,
    pub bump: u8,
}

impl AccessGrant {
    pub const SPACE: usize = 8 + 32 + 32 + 8 + 8 + 8 + 8 + 1 + 8 + 1;
}
