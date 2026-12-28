use anchor_lang::prelude::*;
use crate::state::splitter_info::*;
use crate::state::token_stats::*;
use crate::state::user_info::*;
use crate::state::balance_info::*;

use crate::errors::MultiSplitterErrors;
use super::read_payout_balance;
use super::save_accrual;
use super::save_rps;


/// Validates that a newly added user is neither zero nor the splitter PDA itself.
pub fn validate_new_user(splitter_key: Pubkey, user: Pubkey) -> Result<()> {
    require!(
        user != Pubkey::default() && user != splitter_key,
        MultiSplitterErrors::InvalidUser
    );
    Ok(())
}

pub fn add_user(ctx: Context<AddUser>, user: Pubkey, shares: u64) -> Result<()> {
    validate_new_user(ctx.accounts.splitter_info.key(), user)?;
    require!(shares > 0, MultiSplitterErrors::InvalidShares);
    let current_balance = read_payout_balance(&ctx.accounts.splitter_info, ctx.remaining_accounts)?;
    ctx.accounts.sol_balance_info.accrual = 0;
    ctx.accounts.sol_balance_info.withdrawn = 0;
    save_rps(current_balance, &ctx.accounts.splitter_info, &mut ctx.accounts.sol_token_stats);
    save_accrual(current_balance, &ctx.accounts.splitter_info, &ctx.accounts.user_info, &ctx.accounts.sol_token_stats, &mut ctx.accounts.sol_balance_info);
    ctx.accounts.splitter_info.total_users = ctx.accounts.splitter_info.total_users
        .checked_add(1)
        .ok_or(MultiSplitterErrors::MathOverflow)?;
    ctx.accounts.splitter_info.total_shares = ctx.accounts.splitter_info.total_shares
        .checked_add(shares)
        .ok_or(MultiSplitterErrors::MathOverflow)?;
    ctx.accounts.user_info.shares = shares;
    Ok(())
}

#[derive(Accounts)]
#[instruction(user: Pubkey)]
pub struct AddUser<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,
    // onlyOwner
    #[account(
        mut,
        constraint = splitter_info.owner == signer.key() @ MultiSplitterErrors::Unauthorized,
        constraint = user != Pubkey::default() && user != splitter_info.key() @ MultiSplitterErrors::InvalidUser
    )]
    pub splitter_info: Account<'info, SplitterInfo>,
    //create SOL token splitter record
    #[account(
            init,
            seeds = [splitter_info.key().as_ref(), user.key().as_ref()],
            bump,
            payer = signer,
            space = 64
          )]
    pub user_info: Account<'info, UserInfo>,
    #[account(
        init,
        seeds = [splitter_info.key().as_ref(), user.key().as_ref(), "SOL".as_bytes()],
        bump,
        payer = signer,
        space = 3*64
      )]
    pub sol_balance_info: Account<'info, BalanceInfo>,
    #[account(
        mut,
        seeds = [splitter_info.key().as_ref(), "SOL".as_bytes()],
        bump
    )]
    pub sol_token_stats: Account<'info, TokenStats>,
    pub system_program: Program<'info, System>
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_zero_and_self_splitter_user() {
        let splitter = Pubkey::new_unique();
        let valid_user = Pubkey::new_unique();
        assert!(validate_new_user(splitter, Pubkey::default()).is_err());
        assert!(validate_new_user(splitter, splitter).is_err());
        assert!(validate_new_user(splitter, valid_user).is_ok());
    }
}