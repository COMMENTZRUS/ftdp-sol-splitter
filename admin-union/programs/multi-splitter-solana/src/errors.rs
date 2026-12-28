use anchor_lang::error_code;

#[error_code]
pub enum MultiSplitterErrors {
    #[msg("Insufficient balance")]
    InsufficientBalance,
    #[msg("Math overflow")]
    MathOverflow,
    #[msg("Invalid share amount")]
    InvalidShares,
    #[msg("Invalid owner pubkey")]
    InvalidOwner,
    #[msg("Unauthorized")]
    Unauthorized,
    #[msg("No shares to distribute")]
    NoSharesToDistribute,
    #[msg("Invalid splitter ID (must be 1..=32 bytes)")]
    InvalidSplitterId,
    #[msg("Invalid token account program owner")]
    InvalidAccountOwner,
    #[msg("Invalid SPL token program")]
    InvalidTokenProgram,
    #[msg("Token account mint mismatch")]
    MintMismatch,
    #[msg("Token account owner mismatch")]
    TokenAccountOwnerMismatch,
    #[msg("Caller is not the pending admin")]
    NotPendingAdmin,
    #[msg("Invalid beneficiary pubkey")]
    InvalidBeneficiary,
    #[msg("Insufficient unallocated balance")]
    InsufficientUnallocated,
    #[msg("Math underflow")]
    MathUnderflow,
    #[msg("Invalid beneficiary companion PDA")]
    InvalidBeneficiaryAccount,
    #[msg("Invalid buyer pubkey")]
    InvalidBuyer,
    #[msg("Invalid access scope bitmask")]
    InvalidAccessScope,
    #[msg("Access grant expiry must be in the future")]
    InvalidGrantExpiry,
    #[msg("Invalid access grant companion PDA")]
    InvalidAccessGrantAccount,
    #[msg("Invalid user pubkey")]
    InvalidUser,
}
