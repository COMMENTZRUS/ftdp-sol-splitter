use anchor_lang::prelude::*;

use crate::errors::MultiSplitterErrors;
use crate::state::{SplitterInfo, UserBeneficiary, UserInfo, BENEFICIARY_SEED};

/// Resolves an optional withdrawal beneficiary override from a validated `UserBeneficiary` record.
pub fn resolve_beneficiary(
    splitter_key: Pubkey,
    user_key: Pubkey,
    record: Option<&UserBeneficiary>,
) -> Result<Pubkey> {
    match record {
        None => Ok(user_key),
        Some(rec) => {
            require_keys_eq!(rec.splitter, splitter_key, MultiSplitterErrors::InvalidBeneficiaryAccount);
            require_keys_eq!(rec.user, user_key, MultiSplitterErrors::InvalidBeneficiaryAccount);
            require!(rec.beneficiary != Pubkey::default(), MultiSplitterErrors::InvalidBeneficiary);
            Ok(rec.beneficiary)
        }
    }
}

pub fn set_beneficiary(ctx: Context<SetBeneficiary>, new_beneficiary: Pubkey) -> Result<()> {
    require!(new_beneficiary != Pubkey::default(), MultiSplitterErrors::InvalidBeneficiary);

    let splitter_key = ctx.accounts.splitter_info.key();
    let user_key = ctx.accounts.signer.key();
    let rec = &mut ctx.accounts.user_beneficiary;
    rec.splitter = splitter_key;
    rec.user = user_key;
    rec.beneficiary = new_beneficiary;
    rec.bump = ctx.bumps.user_beneficiary;

    emit!(BeneficiaryUpdated {
        splitter: splitter_key,
        user: user_key,
        beneficiary: new_beneficiary,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct SetBeneficiary<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,
    pub splitter_info: Account<'info, SplitterInfo>,
    #[account(
        seeds = [splitter_info.key().as_ref(), signer.key().as_ref()],
        bump
    )]
    pub user_info: Account<'info, UserInfo>,
    #[account(
        init_if_needed,
        payer = signer,
        space = UserBeneficiary::SPACE,
        seeds = [BENEFICIARY_SEED, splitter_info.key().as_ref(), signer.key().as_ref()],
        bump
    )]
    pub user_beneficiary: Account<'info, UserBeneficiary>,
    pub system_program: Program<'info, System>,
}

#[event]
pub struct BeneficiaryUpdated {
    pub splitter: Pubkey,
    pub user: Pubkey,
    pub beneficiary: Pubkey,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_default_and_overridden_beneficiary_safely() {
        let splitter = Pubkey::new_unique();
        let other_splitter = Pubkey::new_unique();
        let user = Pubkey::new_unique();
        let cold_wallet = Pubkey::new_unique();

        assert_eq!(resolve_beneficiary(splitter, user, None).unwrap(), user);

        let valid = UserBeneficiary {
            splitter,
            user,
            beneficiary: cold_wallet,
            bump: 255,
        };
        assert_eq!(resolve_beneficiary(splitter, user, Some(&valid)).unwrap(), cold_wallet);

        // Wrong splitter rejected
        assert!(resolve_beneficiary(other_splitter, user, Some(&valid)).is_err());

        // Default zero beneficiary rejected
        let zero = UserBeneficiary {
            splitter,
            user,
            beneficiary: Pubkey::default(),
            bump: 255,
        };
        assert!(resolve_beneficiary(splitter, user, Some(&zero)).is_err());
    }
}
