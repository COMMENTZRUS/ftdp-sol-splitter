use anchor_lang::prelude::*;

use crate::errors::MultiSplitterErrors;
use crate::state::{PendingAdmin, SplitterInfo, PENDING_ADMIN_SEED};

pub fn transfer_ownership(
    ctx: Context<TransferOwnership>,
    new_owner: Pubkey,
) -> Result<()> {
    require!(new_owner != Pubkey::default(), MultiSplitterErrors::InvalidOwner);
    // Clear any initialized PendingAdmin PDA so an A -> B -> A round-trip cannot resurrect stale proposal C.
    if !ctx.accounts.pending_admin.data_is_empty()
        && *ctx.accounts.pending_admin.owner == *ctx.program_id
    {
        let mut pending = Account::<PendingAdmin>::try_from(&ctx.accounts.pending_admin)?;
        pending.pending_admin = Pubkey::default();
        pending.proposed_by = Pubkey::default();
        pending.exit(ctx.program_id)?;
    }
    ctx.accounts.splitter_info.owner = new_owner;
    Ok(())
}

#[derive(Accounts)]
pub struct TransferOwnership<'info> {
    pub signer: Signer<'info>,
    // onlyOwner
    #[account(mut, constraint = splitter_info.owner == signer.key() @ MultiSplitterErrors::Unauthorized)]
    pub splitter_info: Account<'info, SplitterInfo>,
    /// CHECK: Optional initialized or uninitialized PendingAdmin PDA verified by seeds; cleared if present.
    #[account(mut, seeds = [PENDING_ADMIN_SEED, splitter_info.key().as_ref()], bump)]
    pub pending_admin: UncheckedAccount<'info>,
}
