use anchor_lang::prelude::*;

use crate::errors::MultiSplitterErrors;
use crate::read_verified_token_account;
use crate::state::{SplitterInfo, TokenStats};

/// Pure accounting transition for sweeping parked `unallocated` funds out to a treasury wallet.
/// Decrements `unallocated` and increments `total_withdrawn` so `total_received = balance + total_withdrawn`
/// stays strictly invariant across future `save_rps` checkpoints.
pub fn apply_sweep_unallocated(token_stats: &mut TokenStats, amount: u64) -> Result<()> {
    require!(
        amount > 0 && amount <= token_stats.unallocated,
        MultiSplitterErrors::InsufficientUnallocated
    );
    token_stats.unallocated = token_stats
        .unallocated
        .checked_sub(amount)
        .ok_or(MultiSplitterErrors::MathUnderflow)?;
    token_stats.total_withdrawn = token_stats
        .total_withdrawn
        .checked_add(amount)
        .ok_or(MultiSplitterErrors::MathOverflow)?;
    Ok(())
}

/// Owner-gated sweep of parked `unallocated` funds (received while `total_shares == 0`).
/// - SOL mode (`payout_mint == Pubkey::default()`): `remaining_accounts = [recipient (mut)]`
/// - SPL/USDC mode (`payout_mint != Pubkey::default()`):
///   `remaining_accounts = [splitter_vault_ata (mut), recipient_ata (mut), spl_token_program]`
pub fn sweep_unallocated<'info>(
    ctx: Context<'_, '_, 'info, 'info, SweepUnallocated<'info>>,
    amount: u64,
) -> Result<()> {
    // L-9: Checkpoint pre-share deposits into `unallocated` before sweeping.
    let current_balance = crate::read_payout_balance(&ctx.accounts.splitter_info, ctx.remaining_accounts)?;
    crate::save_rps(current_balance, &ctx.accounts.splitter_info, &mut ctx.accounts.sol_token_stats);
    apply_sweep_unallocated(&mut ctx.accounts.sol_token_stats, amount)?;

    let payout_mint = ctx.accounts.splitter_info.payout_mint;
    let splitter_key = ctx.accounts.splitter_info.key();
    let recipient_owner: Pubkey;

    if payout_mint == Pubkey::default() {
        if ctx.remaining_accounts.is_empty() {
            return Err(ProgramError::NotEnoughAccountKeys.into());
        }
        let from_pubkey = ctx.accounts.splitter_info.to_account_info();
        let to_pubkey = ctx.remaining_accounts[0].clone();
        require!(
            to_pubkey.key() != Pubkey::default()
                && to_pubkey.key() != splitter_key
                && to_pubkey.key() != ctx.accounts.sol_token_stats.key()
                && !to_pubkey.executable,
            MultiSplitterErrors::InvalidBeneficiary
        );
        require!(
            from_pubkey.lamports().saturating_sub(amount)
                >= ctx.accounts.splitter_info.initial_lamports,
            MultiSplitterErrors::InsufficientBalance
        );
        **from_pubkey.try_borrow_mut_lamports()? -= amount;
        **to_pubkey.try_borrow_mut_lamports()? += amount;
        recipient_owner = to_pubkey.key();
    } else {
        if ctx.remaining_accounts.len() < 3 {
            return Err(ProgramError::NotEnoughAccountKeys.into());
        }
        let splitter_ata = ctx.remaining_accounts[0].clone();
        let recipient_ata = ctx.remaining_accounts[1].clone();
        let token_program = ctx.remaining_accounts[2].clone();

        require_keys_eq!(
            token_program.key(),
            anchor_spl::token::ID,
            MultiSplitterErrors::InvalidTokenProgram
        );
        // M-6: block self-transfer no-op that corrupts accounting.
        require!(
            recipient_ata.key() != splitter_ata.key(),
            MultiSplitterErrors::InvalidBeneficiary
        );
        // M-7: enforce canonical splitter vault ATA.
        crate::assert_canonical_vault_ata(&splitter_ata.key(), &splitter_key, &payout_mint)?;
        let vault_bal = read_verified_token_account(&splitter_ata, &payout_mint, &splitter_key)?;
        require!(vault_bal >= amount, MultiSplitterErrors::InsufficientBalance);

        // Verify recipient ATA is SPL Token owned and holds the matching payout mint
        require_keys_eq!(
            *recipient_ata.owner,
            anchor_spl::token::ID,
            MultiSplitterErrors::InvalidAccountOwner
        );
        {
            let data = recipient_ata.try_borrow_data()?;
            let recipient_acct = anchor_spl::token::TokenAccount::try_deserialize(&mut &data[..])
                .map_err(|_| error!(MultiSplitterErrors::InvalidAccountOwner))?;
            require_keys_eq!(recipient_acct.mint, payout_mint, MultiSplitterErrors::MintMismatch);
            recipient_owner = recipient_acct.owner;
            // Prevent sweeping into a non-canonical SPL account owned by the splitter PDA (lockup risk).
            require!(
                recipient_owner != splitter_key,
                MultiSplitterErrors::InvalidBeneficiary
            );
        }

        let splitter_id_bytes = ctx.accounts.splitter_info.splitter_id.as_bytes();
        let creator_bytes = ctx.accounts.splitter_info.creator.as_ref();
        let bump = ctx.accounts.splitter_info.bump;
        let signer_seeds: &[&[u8]] = &[splitter_id_bytes, creator_bytes, &[bump]];

        anchor_spl::token::transfer(
            CpiContext::new_with_signer(
                token_program,
                anchor_spl::token::Transfer {
                    from: splitter_ata,
                    to: recipient_ata,
                    authority: ctx.accounts.splitter_info.to_account_info(),
                },
                &[signer_seeds],
            ),
            amount,
        )?;
    }

    emit!(UnallocatedSwept {
        splitter: splitter_key,
        recipient: recipient_owner,
        amount,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct SweepUnallocated<'info> {
    pub signer: Signer<'info>,
    #[account(mut, constraint = splitter_info.owner == signer.key() @ MultiSplitterErrors::Unauthorized)]
    pub splitter_info: Account<'info, SplitterInfo>,
    #[account(
        mut,
        seeds = [splitter_info.key().as_ref(), "SOL".as_bytes()],
        bump
    )]
    pub sol_token_stats: Account<'info, TokenStats>,
}

#[event]
pub struct UnallocatedSwept {
    pub splitter: Pubkey,
    pub recipient: Pubkey,
    pub amount: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_unallocated_preserves_total_received_invariant() {
        let mut stats = TokenStats {
            last_recorded_total_received: 1_000_000,
            total_withdrawn: 0,
            last_recorded_rps: 0,
            unallocated: 1_000_000,
        };

        // Zero and over-sweep rejected
        assert!(apply_sweep_unallocated(&mut stats, 0).is_err());
        assert!(apply_sweep_unallocated(&mut stats, 1_000_001).is_err());

        // Partial sweep preserves total_received = (1_000_000 - 400_000) + 400_000 = 1_000_000
        apply_sweep_unallocated(&mut stats, 400_000).unwrap();
        assert_eq!(stats.unallocated, 600_000);
        assert_eq!(stats.total_withdrawn, 400_000);
        assert_eq!(600_000u64 + stats.total_withdrawn, stats.last_recorded_total_received);

        // Sweep remaining balance cleanly
        apply_sweep_unallocated(&mut stats, 600_000).unwrap();
        assert_eq!(stats.unallocated, 0);
        assert_eq!(stats.total_withdrawn, 1_000_000);
        assert!(apply_sweep_unallocated(&mut stats, 1).is_err());
    }
}
