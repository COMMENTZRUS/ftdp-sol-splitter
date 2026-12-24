use anchor_lang::prelude::*;
use instructions::*;

pub mod errors;
pub mod instructions;
pub mod state;

declare_id!("5wHkEuLUCebJJ99fTbCqDJsHd6sY2ydfabcUTSb1y8uK");

#[program]
pub mod multi_splitter_solana {

    use super::*;

    pub fn initialize(ctx: Context<InitSplitter>, splitter_id: String, payout_mint: Pubkey) -> Result<()> {
        instructions::initialize(ctx, splitter_id, payout_mint)
    }

    pub fn add_user(ctx: Context<AddUser>, user: Pubkey, shares: u64) -> Result<()> {
        instructions::add_user(ctx, user, shares)
    }

    pub fn modify_shares(
        ctx: Context<ModifyShares>,
        user: Pubkey,
        shares: u64) -> Result<()> {
        instructions::modify_shares(ctx, user, shares)
    }

    // amount 0 means withdraw ALL
    pub fn withdraw<'info>(ctx: Context<'_, '_, 'info, 'info, Withdraw<'info>>, amount: u64) -> Result<()> {
        instructions::withdraw(ctx, amount)
    }

    pub fn transfer_ownership(
        ctx: Context<TransferOwnership>,
        new_owner: Pubkey,
    ) -> Result<()> {
        instructions::transfer_ownership(ctx, new_owner)
    }

    pub fn propose_admin(
        ctx: Context<ProposeAdmin>,
        new_admin: Pubkey,
    ) -> Result<()> {
        instructions::propose_admin(ctx, new_admin)
    }

    pub fn accept_admin(ctx: Context<AcceptAdmin>) -> Result<()> {
        instructions::accept_admin(ctx)
    }

    pub fn cancel_admin_transfer(ctx: Context<CancelAdminTransfer>) -> Result<()> {
        instructions::cancel_admin_transfer(ctx)
    }

    pub fn set_beneficiary(
        ctx: Context<SetBeneficiary>,
        new_beneficiary: Pubkey,
    ) -> Result<()> {
        instructions::set_beneficiary(ctx, new_beneficiary)
    }

    pub fn release_unallocated(ctx: Context<ReleaseUnallocated>) -> Result<()> {
        instructions::release_unallocated(ctx)
    }

    pub fn sweep_unallocated<'info>(
        ctx: Context<'_, '_, 'info, 'info, SweepUnallocated<'info>>,
        amount: u64,
    ) -> Result<()> {
        instructions::sweep_unallocated(ctx, amount)
    }

    pub fn grant_access(
        ctx: Context<GrantAccess>,
        buyer: Pubkey,
        scope_mask: u64,
        expires_at: i64,
        paid_usdc_base_units: u64,
    ) -> Result<()> {
        instructions::grant_access(ctx, buyer, scope_mask, expires_at, paid_usdc_base_units)
    }

    pub fn revoke_access(ctx: Context<RevokeAccess>, buyer: Pubkey) -> Result<()> {
        instructions::revoke_access(ctx, buyer)
    }
}
