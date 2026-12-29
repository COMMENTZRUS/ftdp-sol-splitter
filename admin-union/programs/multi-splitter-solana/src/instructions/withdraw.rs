use crate::errors::MultiSplitterErrors;
use crate::instructions::set_beneficiary::resolve_beneficiary;
use crate::state::balance_info::*;
use crate::state::beneficiary_info::*;
use crate::state::splitter_info::*;
use crate::state::token_stats::*;
use crate::state::user_info::*;
use crate::{available_allotment, read_payout_balance, read_verified_token_account};

use anchor_lang::prelude::*;

fn load_verified_beneficiary(
    splitter_key: &Pubkey,
    user_key: &Pubkey,
    pda_account: &AccountInfo,
) -> Result<Pubkey> {
    let (expected_pda, _) = Pubkey::find_program_address(
        &[BENEFICIARY_SEED, splitter_key.as_ref(), user_key.as_ref()],
        &crate::ID,
    );
    require_keys_eq!(
        pda_account.key(),
        expected_pda,
        MultiSplitterErrors::InvalidBeneficiaryAccount
    );
    require_keys_eq!(
        *pda_account.owner,
        crate::ID,
        MultiSplitterErrors::InvalidBeneficiaryAccount
    );
    let data = pda_account.try_borrow_data()?;
    let rec = UserBeneficiary::try_deserialize(&mut &data[..])
        .map_err(|_| error!(MultiSplitterErrors::InvalidBeneficiaryAccount))?;
    resolve_beneficiary(*splitter_key, *user_key, Some(&rec))
}

// amount 0 means withdraw ALL.
// Supports native USDC / SPL Token payouts (`payout_mint != Pubkey::default()`):
//   - Legacy: `remaining_accounts = [splitter_vault_ata (mut), user_payout_ata (mut), spl_token_program]`
//   - With beneficiary override: `[splitter_vault_ata (mut), beneficiary_ata (mut), spl_token_program, user_beneficiary_pda]`
// And legacy SOL mode (`payout_mint == Pubkey::default()`):
//   - Legacy: `remaining_accounts = []`
//   - With beneficiary override: `[user_beneficiary_pda, beneficiary_recipient (mut)]`
//
// Beneficiary PDA note: Passing `UserBeneficiary` in `remaining_accounts` is opt-in. If omitted,
// funds withdraw directly to the signing `user` (or `user`'s payout ATA). Because `Withdraw`
// requires `signer == user`, omitting the PDA is not a privilege escalation; clients that enforce
// a configured cold-wallet redirect should always pass the `UserBeneficiary` PDA explicitly.
pub fn withdraw<'info>(ctx: Context<'_, '_, 'info, 'info, Withdraw<'info>>, amount: u64) -> Result<()> {
    let current_balance = read_payout_balance(&ctx.accounts.splitter_info, ctx.remaining_accounts)?;
    let balance: u64 = available_allotment(
        current_balance,
        &ctx.accounts.splitter_info,
        &ctx.accounts.user_info,
        &ctx.accounts.sol_token_stats,
        &ctx.accounts.sol_balance_info,
    );

    if amount > balance {
        return err!(MultiSplitterErrors::InsufficientBalance);
    }
    let to_withdraw: u64 = if amount == 0 { balance } else { amount };

    if to_withdraw > 0 {
        let splitter_key = ctx.accounts.splitter_info.key();
        let user_key = ctx.accounts.user.key();
        let payout_mint = ctx.accounts.splitter_info.payout_mint;

        if payout_mint == Pubkey::default() {
            // Native SOL mode: preserve rent-exempt reserve (`initial_lamports`)
            let from_pubkey = ctx.accounts.splitter_info.to_account_info();
            if ctx.remaining_accounts.len() == 1 {
                return Err(ProgramError::NotEnoughAccountKeys.into());
            }
            // Opt-in UserBeneficiary PDA: omitted -> direct withdrawal to signing `user`.
            let to_pubkey = if ctx.remaining_accounts.len() >= 2 {
                let target_beneficiary = load_verified_beneficiary(
                    &splitter_key,
                    &user_key,
                    &ctx.remaining_accounts[0],
                )?;
                let recipient = ctx.remaining_accounts[1].clone();
                require_keys_eq!(
                    recipient.key(),
                    target_beneficiary,
                    MultiSplitterErrors::InvalidBeneficiaryAccount
                );
                recipient
            } else {
                ctx.accounts.user.to_account_info()
            };
            require!(
                to_pubkey.key() != splitter_key && !to_pubkey.executable,
                MultiSplitterErrors::InvalidBeneficiary
            );
            require!(
                from_pubkey.lamports().saturating_sub(to_withdraw) >= ctx.accounts.splitter_info.initial_lamports,
                MultiSplitterErrors::InsufficientBalance
            );
            // CEI: update accounting state before lamport transfer.
            ctx.accounts.sol_balance_info.withdrawn = ctx.accounts.sol_balance_info.withdrawn
                .checked_add(to_withdraw)
                .ok_or(MultiSplitterErrors::MathOverflow)?;
            ctx.accounts.sol_token_stats.total_withdrawn = ctx.accounts.sol_token_stats.total_withdrawn
                .checked_add(to_withdraw)
                .ok_or(MultiSplitterErrors::MathOverflow)?;
            **from_pubkey.try_borrow_mut_lamports()? -= to_withdraw;
            **to_pubkey.try_borrow_mut_lamports()? += to_withdraw;
        } else {
            // USDC / SPL Token mode: CPI transfer from splitter vault ATA -> payout ATA
            if ctx.remaining_accounts.len() < 3 {
                return Err(ProgramError::NotEnoughAccountKeys.into());
            }
            let splitter_ata = ctx.remaining_accounts[0].clone();
            let dest_ata = ctx.remaining_accounts[1].clone();
            let token_program = ctx.remaining_accounts[2].clone();

            require_keys_eq!(
                token_program.key(),
                anchor_spl::token::ID,
                MultiSplitterErrors::InvalidTokenProgram
            );
            // Opt-in UserBeneficiary PDA: omitted -> direct withdrawal to signing `user`'s ATA.
            let expected_owner = if ctx.remaining_accounts.len() >= 4 {
                load_verified_beneficiary(&splitter_key, &user_key, &ctx.remaining_accounts[3])?
            } else {
                user_key
            };
            // Verify destination ATA is SPL Token owned, holds `payout_mint`, belongs to `expected_owner`,
            // and is distinct from `splitter_ata` (M-6 self-transfer no-op guard).
            require!(
                dest_ata.key() != splitter_ata.key(),
                MultiSplitterErrors::InvalidBeneficiary
            );
            read_verified_token_account(&dest_ata, &payout_mint, &expected_owner)?;

            // CEI: update accounting state before SPL Token CPI transfer.
            ctx.accounts.sol_balance_info.withdrawn = ctx.accounts.sol_balance_info.withdrawn
                .checked_add(to_withdraw)
                .ok_or(MultiSplitterErrors::MathOverflow)?;
            ctx.accounts.sol_token_stats.total_withdrawn = ctx.accounts.sol_token_stats.total_withdrawn
                .checked_add(to_withdraw)
                .ok_or(MultiSplitterErrors::MathOverflow)?;

            let splitter_id_bytes = ctx.accounts.splitter_info.splitter_id.as_bytes();
            let creator_bytes = ctx.accounts.splitter_info.creator.as_ref();
            let bump = ctx.accounts.splitter_info.bump;
            let signer_seeds: &[&[u8]] = &[splitter_id_bytes, creator_bytes, &[bump]];

            anchor_spl::token::transfer(
                CpiContext::new_with_signer(
                    token_program,
                    anchor_spl::token::Transfer {
                        from: splitter_ata,
                        to: dest_ata,
                        authority: ctx.accounts.splitter_info.to_account_info(),
                    },
                    &[signer_seeds],
                ),
                to_withdraw,
            )?;
        }
    }

    Ok(())
}

#[derive(Accounts)]
#[instruction()]
pub struct Withdraw<'info> {
    #[account(constraint = signer.key() == user.key() @ MultiSplitterErrors::Unauthorized)]
    pub signer: Signer<'info>,
    #[account(mut)]
    pub user: SystemAccount<'info>,
    #[account(mut)]
    pub splitter_info: Account<'info, SplitterInfo>,
    //create SOL token splitter record
    #[account(
            mut,
            seeds = [splitter_info.key().as_ref(), user.key().as_ref()],
            bump,
          )]
    pub user_info: Account<'info, UserInfo>,
    #[account(
        mut,
        seeds = [splitter_info.key().as_ref(), user.key().as_ref(), "SOL".as_bytes()],
        bump
      )]
    pub sol_balance_info: Account<'info, BalanceInfo>,
    #[account(
        mut,
        seeds = [splitter_info.key().as_ref(), "SOL".as_bytes()],
        bump
    )]
    pub sol_token_stats: Account<'info, TokenStats>
}
