use anchor_lang::prelude::*;

use crate::errors::MultiSplitterErrors;
use crate::state::{PendingAdmin, SplitterInfo, PENDING_ADMIN_SEED};

/// Pure two-step admin proposal helper (unit-testable off-chain).
pub fn apply_propose_admin(
    splitter_key: Pubkey,
    current_admin: Pubkey,
    pending: &mut PendingAdmin,
    new_admin: Pubkey,
) -> Result<()> {
    require!(
        new_admin != Pubkey::default() && new_admin != splitter_key,
        MultiSplitterErrors::InvalidOwner
    );
    pending.splitter = splitter_key;
    pending.proposed_by = current_admin;
    pending.pending_admin = new_admin;
    Ok(())
}

/// Pure two-step admin acceptance helper (unit-testable off-chain).
/// Enforces `pending.proposed_by == splitter.owner` so legacy `transfer_ownership`
/// immediately invalidates stale pending admin proposals (H-7).
pub fn apply_accept_admin(
    splitter_key: Pubkey,
    splitter: &mut SplitterInfo,
    pending: &mut PendingAdmin,
    caller: Pubkey,
) -> Result<Pubkey> {
    require_keys_eq!(pending.splitter, splitter_key, MultiSplitterErrors::Unauthorized);
    require_keys_eq!(pending.proposed_by, splitter.owner, MultiSplitterErrors::Unauthorized);
    require!(
        pending.pending_admin != Pubkey::default() && caller == pending.pending_admin,
        MultiSplitterErrors::NotPendingAdmin
    );
    let previous = splitter.owner;
    splitter.owner = pending.pending_admin;
    pending.pending_admin = Pubkey::default();
    pending.proposed_by = Pubkey::default();
    Ok(previous)
}

/// Pure cancel helper for pending two-step admin handoff.
pub fn apply_cancel_admin_transfer(
    splitter_key: Pubkey,
    pending: &mut PendingAdmin,
) -> Result<Pubkey> {
    require_keys_eq!(pending.splitter, splitter_key, MultiSplitterErrors::Unauthorized);
    let cancelled = pending.pending_admin;
    pending.pending_admin = Pubkey::default();
    pending.proposed_by = Pubkey::default();
    Ok(cancelled)
}

pub fn propose_admin(ctx: Context<ProposeAdmin>, new_admin: Pubkey) -> Result<()> {
    let splitter_key = ctx.accounts.splitter_info.key();
    let current_admin = ctx.accounts.splitter_info.owner;
    let pending = &mut ctx.accounts.pending_admin;
    apply_propose_admin(splitter_key, current_admin, pending, new_admin)?;
    pending.bump = ctx.bumps.pending_admin;

    emit!(AdminTransferProposed {
        splitter: splitter_key,
        current_admin,
        pending_admin: new_admin,
    });
    Ok(())
}

pub fn accept_admin(ctx: Context<AcceptAdmin>) -> Result<()> {
    let splitter_key = ctx.accounts.splitter_info.key();
    let caller = ctx.accounts.pending_admin_signer.key();
    let previous_admin = apply_accept_admin(
        splitter_key,
        &mut ctx.accounts.splitter_info,
        &mut ctx.accounts.pending_admin,
        caller,
    )?;

    emit!(AdminTransferred {
        splitter: splitter_key,
        previous_admin,
        new_admin: ctx.accounts.splitter_info.owner,
    });
    Ok(())
}

pub fn cancel_admin_transfer(ctx: Context<CancelAdminTransfer>) -> Result<()> {
    let splitter_key = ctx.accounts.splitter_info.key();
    let cancelled = apply_cancel_admin_transfer(splitter_key, &mut ctx.accounts.pending_admin)?;

    emit!(AdminTransferCancelled {
        splitter: splitter_key,
        current_admin: ctx.accounts.splitter_info.owner,
        cancelled_pending_admin: cancelled,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct ProposeAdmin<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,
    #[account(constraint = splitter_info.owner == signer.key() @ MultiSplitterErrors::Unauthorized)]
    pub splitter_info: Account<'info, SplitterInfo>,
    #[account(
        init_if_needed,
        payer = signer,
        space = PendingAdmin::SPACE,
        seeds = [PENDING_ADMIN_SEED, splitter_info.key().as_ref()],
        bump
    )]
    pub pending_admin: Account<'info, PendingAdmin>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct AcceptAdmin<'info> {
    pub pending_admin_signer: Signer<'info>,
    #[account(mut)]
    pub splitter_info: Account<'info, SplitterInfo>,
    #[account(
        mut,
        seeds = [PENDING_ADMIN_SEED, splitter_info.key().as_ref()],
        bump = pending_admin.bump,
        constraint = pending_admin.splitter == splitter_info.key() @ MultiSplitterErrors::Unauthorized,
        constraint = pending_admin.proposed_by == splitter_info.owner @ MultiSplitterErrors::Unauthorized,
        constraint = pending_admin.pending_admin == pending_admin_signer.key() @ MultiSplitterErrors::NotPendingAdmin
    )]
    pub pending_admin: Account<'info, PendingAdmin>,
}

#[derive(Accounts)]
pub struct CancelAdminTransfer<'info> {
    pub signer: Signer<'info>,
    #[account(constraint = splitter_info.owner == signer.key() @ MultiSplitterErrors::Unauthorized)]
    pub splitter_info: Account<'info, SplitterInfo>,
    #[account(
        mut,
        seeds = [PENDING_ADMIN_SEED, splitter_info.key().as_ref()],
        bump = pending_admin.bump,
        constraint = pending_admin.splitter == splitter_info.key() @ MultiSplitterErrors::Unauthorized
    )]
    pub pending_admin: Account<'info, PendingAdmin>,
}

#[event]
pub struct AdminTransferProposed {
    pub splitter: Pubkey,
    pub current_admin: Pubkey,
    pub pending_admin: Pubkey,
}

#[event]
pub struct AdminTransferred {
    pub splitter: Pubkey,
    pub previous_admin: Pubkey,
    pub new_admin: Pubkey,
}

#[event]
pub struct AdminTransferCancelled {
    pub splitter: Pubkey,
    pub current_admin: Pubkey,
    pub cancelled_pending_admin: Pubkey,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_step_admin_proposal_and_acceptance() {
        let splitter_key = Pubkey::new_unique();
        let owner = Pubkey::new_unique();
        let new_owner = Pubkey::new_unique();
        let candidate = Pubkey::new_unique();
        let attacker = Pubkey::new_unique();

        let mut splitter = SplitterInfo {
            owner,
            ..Default::default()
        };
        let mut pending = PendingAdmin::default();

        // Zero and self-splitter pubkeys rejected
        assert!(apply_propose_admin(splitter_key, owner, &mut pending, Pubkey::default()).is_err());
        assert!(apply_propose_admin(splitter_key, owner, &mut pending, splitter_key).is_err());

        // Propose candidate
        apply_propose_admin(splitter_key, owner, &mut pending, candidate).unwrap();
        assert_eq!(pending.pending_admin, candidate);
        assert_eq!(pending.proposed_by, owner);
        assert_eq!(splitter.owner, owner);

        // Wrong signer cannot accept
        assert!(apply_accept_admin(splitter_key, &mut splitter, &mut pending, attacker).is_err());
        assert_eq!(splitter.owner, owner);

        // H-7: Legacy transfer_ownership clears & invalidates stale pending_admin so A -> B -> A cannot resurrect C
        let cancelled = apply_cancel_admin_transfer(splitter_key, &mut pending).unwrap();
        assert_eq!(cancelled, candidate);
        splitter.owner = new_owner;
        assert!(apply_accept_admin(splitter_key, &mut splitter, &mut pending, candidate).is_err());
        splitter.owner = owner;
        assert!(apply_accept_admin(splitter_key, &mut splitter, &mut pending, candidate).is_err());
        assert_eq!(splitter.owner, owner);
        assert_eq!(pending.pending_admin, Pubkey::default());
        assert_eq!(pending.proposed_by, Pubkey::default());

        // New owner proposes & candidate accepts cleanly
        splitter.owner = new_owner;
        apply_propose_admin(splitter_key, new_owner, &mut pending, candidate).unwrap();
        let prev = apply_accept_admin(splitter_key, &mut splitter, &mut pending, candidate).unwrap();
        assert_eq!(prev, new_owner);
        assert_eq!(splitter.owner, candidate);
        assert_eq!(pending.pending_admin, Pubkey::default());
        assert_eq!(pending.proposed_by, Pubkey::default());

        // Replay fails
        assert!(apply_accept_admin(splitter_key, &mut splitter, &mut pending, candidate).is_err());
    }
}
