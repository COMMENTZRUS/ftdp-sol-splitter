use anchor_lang::prelude::*;
use crate::errors::MultiSplitterErrors;
use crate::state::splitter_info::*;
use crate::state::token_stats::*;

/// Maximum byte length allowed for `splitter_id`, matching Solana's per-seed PDA limit (`MAX_SEED_LEN = 32`).
pub const MAX_SPLITTER_ID_LEN: usize = 32;

/// Validates `splitter_id` byte length fits inside a single Solana PDA seed (`1..=32` bytes).
pub fn validate_splitter_id(splitter_id: &str) -> Result<()> {
    require!(
        !splitter_id.is_empty() && splitter_id.len() <= MAX_SPLITTER_ID_LEN,
        MultiSplitterErrors::InvalidSplitterId
    );
    Ok(())
}

/// Validates that a non-default payout mint is passed in `remaining_accounts`,
/// owned by classic SPL Token (`anchor_spl::token::ID`), and deserializes as a valid Mint
/// so Token-2022 payout mints cannot lock funds.
pub fn validate_payout_mint(payout_mint: Pubkey, remaining_accounts: &[AccountInfo]) -> Result<()> {
    if payout_mint == Pubkey::default() {
        return Ok(());
    }
    let mint_info = remaining_accounts
        .iter()
        .find(|acct| acct.key() == payout_mint)
        .ok_or(error!(MultiSplitterErrors::InvalidAccountOwner))?;
    require_keys_eq!(
        *mint_info.owner,
        anchor_spl::token::ID,
        MultiSplitterErrors::InvalidAccountOwner
    );
    let data = mint_info.try_borrow_data()?;
    anchor_spl::token::Mint::try_deserialize(&mut &data[..])
        .map_err(|_| error!(MultiSplitterErrors::MintMismatch))?;
    Ok(())
}

pub fn initialize(ctx: Context<InitSplitter>, splitter_id: String, payout_mint: Pubkey) -> Result<()> {
    validate_splitter_id(&splitter_id)?;
    validate_payout_mint(payout_mint, ctx.remaining_accounts)?;
    msg!("Initializing FTDP Admin Union: {:?}, payout_mint: {:?}", splitter_id, payout_mint);
    ctx.accounts.splitter_info.owner = ctx.accounts.signer.key();
    ctx.accounts.splitter_info.creator = ctx.accounts.signer.key();
    ctx.accounts.splitter_info.payout_mint = payout_mint;
    ctx.accounts.splitter_info.initial_lamports = ctx.accounts.splitter_info.get_lamports();
    ctx.accounts.splitter_info.total_users = 0;
    ctx.accounts.splitter_info.total_shares = 0;
    ctx.accounts.splitter_info.bump = ctx.bumps.splitter_info;
    ctx.accounts.splitter_info.splitter_id = splitter_id;
    ctx.accounts.sol_token_stats.last_recorded_rps = 0u128;
    ctx.accounts.sol_token_stats.last_recorded_total_received = 0;
    ctx.accounts.sol_token_stats.total_withdrawn = 0;
    ctx.accounts.sol_token_stats.unallocated = 0;

    Ok(())
}

#[derive(Accounts)]
#[instruction(splitter_id : String)]
pub struct InitSplitter<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,

    #[account(
    init,
    seeds = [splitter_id.as_bytes(), signer.key().as_ref()],
    bump,
    payer = signer,
    space = 3*64 + 32
  )]
    pub splitter_info: Account<'info, SplitterInfo>,

    //create SOL token splitter record
    #[account(
    init,
    seeds = [splitter_info.key().as_ref(), "SOL".as_bytes()],
    bump,
    payer = signer,
    space = 3*64
  )]
    pub sol_token_stats: Account<'info, TokenStats>,
    pub system_program: Program<'info, System>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitter_id_length_boundary_matches_solana_seed_limit() {
        assert!(validate_splitter_id("").is_err());
        assert!(validate_splitter_id("a").is_ok());
        assert!(validate_splitter_id(&"a".repeat(32)).is_ok());
        assert!(validate_splitter_id(&"a".repeat(33)).is_err());
        assert!(validate_splitter_id(&"a".repeat(48)).is_err());
        // Multi-byte UTF-8: 16 * 2 bytes = 32 bytes ok; 17 * 2 bytes = 34 bytes rejected
        assert!(validate_splitter_id(&"é".repeat(16)).is_ok());
        assert!(validate_splitter_id(&"é".repeat(17)).is_err());
    }
}
