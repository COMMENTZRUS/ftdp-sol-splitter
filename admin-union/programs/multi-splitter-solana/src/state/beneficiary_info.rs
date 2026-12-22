use anchor_lang::prelude::*;

pub const BENEFICIARY_SEED: &[u8] = b"beneficiary";

/// Companion PDA storing an optional withdrawal beneficiary redirect for a shareholder
/// without altering the existing Mainnet `UserInfo` or `BalanceInfo` Borsh layouts.
#[account]
#[derive(Default)]
pub struct UserBeneficiary {
    pub splitter: Pubkey,
    pub user: Pubkey,
    pub beneficiary: Pubkey,
    pub bump: u8,
}

impl UserBeneficiary {
    pub const SPACE: usize = 8 + 32 + 32 + 32 + 1;
}
