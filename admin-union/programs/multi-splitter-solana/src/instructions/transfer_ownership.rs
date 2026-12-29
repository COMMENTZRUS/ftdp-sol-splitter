use anchor_lang::prelude::*;

use crate::errors::MultiSplitterErrors;
use crate::instructions::admin_transfer::AdminTransferred;
use crate::state::{PendingAdmin, SplitterInfo, PENDING_ADMIN_SEED};

/// Legacy single-step ownership transfer retained for Mainnet backwards compatibility.
/// Clears any initialized `PendingAdmin` PDA to prevent stale proposal resurrection (H-7)
/// and emits the canonical `admin_transfer::AdminTransferred` event (`previous_admin` = old owner,
/// `new_admin` = new owner). Prefer two-step `propose_admin` + `accept_admin` for routine rotations.
pub fn transfer_ownership(
    ctx: Context<TransferOwnership>,
    new_owner: Pubkey,
) -> Result<()> {
    require!(
        new_owner != Pubkey::default() && new_owner != ctx.accounts.splitter_info.key(),
        MultiSplitterErrors::InvalidOwner
    );
    // Clear any initialized PendingAdmin PDA so an A -> B -> A round-trip cannot resurrect stale proposal C.
    if !ctx.accounts.pending_admin.data_is_empty()
        && *ctx.accounts.pending_admin.owner == *ctx.program_id
    {
        let mut data = ctx.accounts.pending_admin.try_borrow_mut_data()?;
        let mut slice: &[u8] = &data;
        let mut pending = PendingAdmin::try_deserialize(&mut slice)?;
        pending.pending_admin = Pubkey::default();
        pending.proposed_by = Pubkey::default();
        let mut out: &mut [u8] = &mut data;
        pending.try_serialize(&mut out)?;
    }
    let old_owner = ctx.accounts.splitter_info.owner;
    ctx.accounts.splitter_info.owner = new_owner;
    emit!(AdminTransferred {
        splitter: ctx.accounts.splitter_info.key(),
        previous_admin: old_owner,
        new_admin: new_owner,
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_transferred_event_compiles_with_expected_fields() {
        let splitter = Pubkey::new_unique();
        let old_owner = Pubkey::new_unique();
        let new_owner = Pubkey::new_unique();
        let ev = AdminTransferred {
            splitter,
            previous_admin: old_owner,
            new_admin: new_owner,
        };
        assert_eq!(ev.splitter, splitter);
        assert_eq!(ev.previous_admin, old_owner);
        assert_eq!(ev.new_admin, new_owner);
    }
}
