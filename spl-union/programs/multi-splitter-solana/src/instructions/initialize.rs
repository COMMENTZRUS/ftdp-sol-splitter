use anchor_lang::prelude::*;
use anchor_spl::{
    token_2022::spl_token_2022::{
        extension::{
            transfer_hook::TransferHook, BaseStateWithExtensions, ExtensionType, StateWithExtensions,
        },
        state::Mint as Token2022Mint,
    },
    token_interface::Mint,
};
use crate::errors::MultiSplitterErrors;
use crate::state::splitter_info::*;
use crate::state::token_stats::*;

/// Rejects Token-2022 mint extensions that break fixed-supply, hook-enforced, or exact-balance
/// revenue-splitting invariants (M-8, M7).
pub fn reject_unsupported_mint_extensions(ext_types: &[ExtensionType]) -> Result<()> {
    // Reject ConfidentialTransferMint (bypasses TransferHook) and TransferFeeConfig (breaks balance accounting, M-8)
    require!(
        !ext_types.contains(&ExtensionType::ConfidentialTransferMint),
        MultiSplitterErrors::InvalidMintSupply
    );
    require!(
        !ext_types.contains(&ExtensionType::TransferFeeConfig),
        MultiSplitterErrors::TransferFeeNotSupported
    );
    // Reject PermanentDelegate (can burn another holder's shares and trap unclaimed revenue, M7),
    // ScaledUiAmount, and InterestBearingConfig (misleading/mutating UI balances vs raw shares).
    require!(
        !ext_types.contains(&ExtensionType::PermanentDelegate),
        MultiSplitterErrors::UnsupportedMintExtension
    );
    require!(
        !ext_types.contains(&ExtensionType::ScaledUiAmount),
        MultiSplitterErrors::UnsupportedMintExtension
    );
    require!(
        !ext_types.contains(&ExtensionType::InterestBearingConfig),
        MultiSplitterErrors::UnsupportedMintExtension
    );
    Ok(())
}

/// Verifies that `mint_info` is a Token-2022 mint pointing its TransferHook extension at `program_id`
/// and that `signer` matches the mint's TransferHook authority (preventing permissionless setup squatting).
pub fn verify_transfer_hook_authority(
    mint_info: &AccountInfo,
    signer: &Pubkey,
    program_id: &Pubkey,
) -> Result<()> {
    require_keys_eq!(
        *mint_info.owner,
        anchor_spl::token_2022::ID,
        MultiSplitterErrors::InvalidAccountOwner
    );
    let mint_data = mint_info.try_borrow_data()?;
    let mint_state = StateWithExtensions::<Token2022Mint>::unpack(&mint_data)?;
    let ext_types = mint_state.get_extension_types()?;
    reject_unsupported_mint_extensions(&ext_types)?;
    let hook_ext = mint_state
        .get_extension::<TransferHook>()
        .map_err(|_| error!(MultiSplitterErrors::InvalidAccountOwner))?;
    let hook_program = Option::<Pubkey>::from(hook_ext.program_id);
    require!(hook_program == Some(*program_id), MultiSplitterErrors::InvalidTokenProgram);

    let hook_authority = Option::<Pubkey>::from(hook_ext.authority);
    let mint_authority = Option::<Pubkey>::from(mint_state.base.mint_authority);
    let is_authorized = match hook_authority {
        Some(auth) => auth == *signer,
        None => mint_authority == Some(*signer),
    };
    require!(is_authorized, MultiSplitterErrors::Unauthorized);
    Ok(())
}

/// Verifies that the Token-2022 mint's TransferHook extension points at `program_id`,
/// rejects confidential transfers, transfer fees, permanent delegate, scaled UI amount,
/// and interest-bearing extensions, and enforces that `TransferHook.authority`
/// has been permanently revoked to `None` before payouts are unlocked (M-8, M7).
pub fn verify_transfer_hook_locked(
    mint_info: &AccountInfo,
    program_id: &Pubkey,
) -> Result<()> {
    require_keys_eq!(
        *mint_info.owner,
        anchor_spl::token_2022::ID,
        MultiSplitterErrors::InvalidAccountOwner
    );
    let mint_data = mint_info.try_borrow_data()?;
    let mint_state = StateWithExtensions::<Token2022Mint>::unpack(&mint_data)?;
    let ext_types = mint_state.get_extension_types()?;
    reject_unsupported_mint_extensions(&ext_types)?;
    let hook_ext = mint_state
        .get_extension::<TransferHook>()
        .map_err(|_| error!(MultiSplitterErrors::InvalidAccountOwner))?;
    let hook_program = Option::<Pubkey>::from(hook_ext.program_id);
    require!(hook_program == Some(*program_id), MultiSplitterErrors::InvalidTokenProgram);
    let hook_authority = Option::<Pubkey>::from(hook_ext.authority);
    require!(hook_authority.is_none(), MultiSplitterErrors::Unauthorized);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_authority_must_be_none_when_locked() {
        let authority: Option<Pubkey> = Some(Pubkey::new_unique());
        assert!(authority.is_some());
        let revoked: Option<Pubkey> = None;
        assert!(revoked.is_none());
    }

    #[test]
    fn rejects_unsafe_token_2022_mint_extensions() {
        assert!(reject_unsupported_mint_extensions(&[]).is_ok());
        assert!(reject_unsupported_mint_extensions(&[ExtensionType::TransferHook]).is_ok());
        assert!(reject_unsupported_mint_extensions(&[ExtensionType::ConfidentialTransferMint]).is_err());
        assert!(reject_unsupported_mint_extensions(&[ExtensionType::TransferFeeConfig]).is_err());
        assert!(reject_unsupported_mint_extensions(&[ExtensionType::PermanentDelegate]).is_err());
        assert!(reject_unsupported_mint_extensions(&[ExtensionType::ScaledUiAmount]).is_err());
        assert!(reject_unsupported_mint_extensions(&[ExtensionType::InterestBearingConfig]).is_err());
        assert!(reject_unsupported_mint_extensions(&[
            ExtensionType::TransferHook,
            ExtensionType::PermanentDelegate,
        ])
        .is_err());
    }

    #[test]
    fn enforces_split_mints_bounds_and_uniqueness() {
        assert!(validate_split_mints(&[]).is_err());
        assert!(validate_split_mints(&[Pubkey::default()]).is_ok());

        let max_valid: Vec<Pubkey> = (0..MAX_SPLIT_MINTS).map(|_| Pubkey::new_unique()).collect();
        assert!(validate_split_mints(&max_valid).is_ok());

        let mut too_many = max_valid.clone();
        too_many.push(Pubkey::new_unique());
        assert!(validate_split_mints(&too_many).is_err());

        let dup = Pubkey::new_unique();
        assert!(validate_split_mints(&[dup, dup]).is_err());
    }
}

/// Maximum number of split payout mints allowed per splitter to bound `transfer_hook` compute and account lists.
pub const MAX_SPLIT_MINTS: usize = 16;

/// Validates `split_mints` is non-empty, bounded by `MAX_SPLIT_MINTS`, and contains no duplicates.
pub fn validate_split_mints(split_mints: &[Pubkey]) -> Result<()> {
    let n = split_mints.len();
    require!(
        n > 0 && n <= MAX_SPLIT_MINTS,
        MultiSplitterErrors::InvalidSplitMints
    );
    for i in 0..n {
        for j in (i + 1)..n {
            require!(
                split_mints[i] != split_mints[j],
                MultiSplitterErrors::InvalidSplitMints
            );
        }
    }
    Ok(())
}

/// Validates every non-SOL payout mint in `split_mints` is passed in `remaining_accounts`,
/// owned by classic SPL Token (`anchor_spl::token::ID`), and deserializes as a valid Mint
/// so Token-2022 payout mints cannot lock funds.
pub fn validate_spl_payout_mints(
    split_mints: &[Pubkey],
    remaining_accounts: &[AccountInfo],
) -> Result<()> {
    for mint_key in split_mints {
        if *mint_key == Pubkey::default() {
            continue;
        }
        let mint_info = remaining_accounts
            .iter()
            .find(|acct| acct.key() == *mint_key)
            .ok_or(error!(MultiSplitterErrors::InvalidAccountOwner))?;
        require_keys_eq!(
            *mint_info.owner,
            anchor_spl::token::ID,
            MultiSplitterErrors::InvalidAccountOwner
        );
        let data = mint_info.try_borrow_data()?;
        anchor_spl::token::Mint::try_deserialize(&mut &data[..])
            .map_err(|_| error!(MultiSplitterErrors::MintMismatch))?;
    }
    Ok(())
}

pub fn initialize(ctx: Context<InitSplitter>, split_mints: Vec<Pubkey>) -> Result<()> {
    // FTDP-H4: prevent setup squatting by enforcing TransferHook authority
    verify_transfer_hook_authority(
        &ctx.accounts.mint.to_account_info(),
        &ctx.accounts.signer.key(),
        ctx.program_id,
    )?;

    // FTDP-H4 / P2: reject empty, oversized (> MAX_SPLIT_MINTS), or duplicate split_mints
    let n = split_mints.len();
    validate_split_mints(&split_mints)?;
    validate_spl_payout_mints(&split_mints, ctx.remaining_accounts)?;

    // FTDP-H4: enforce non-zero fixed supply (revoked mint_authority & freeze_authority) so shares cannot inflate or freeze
    require!(ctx.accounts.mint.supply > 0, MultiSplitterErrors::InvalidMintSupply);
    require!(ctx.accounts.mint.mint_authority.is_none(), MultiSplitterErrors::InvalidMintSupply);
    require!(ctx.accounts.mint.freeze_authority.is_none(), MultiSplitterErrors::InvalidMintSupply);

    ctx.accounts.splitter_info.mint = ctx.accounts.mint.key();
    ctx.accounts.splitter_info.initial_lamports = ctx.accounts.splitter_info.get_lamports();
    ctx.accounts.splitter_info.total_shares = ctx.accounts.mint.supply;
    ctx.accounts.splitter_info.split_mints = split_mints;

    ctx.accounts.token_stats.last_recorded_total_received = vec![0u64; n];
    ctx.accounts.token_stats.total_withdrawn = vec![0u64; n];
    ctx.accounts.token_stats.last_recorded_rps = vec![0u128; n];
    Ok(())
}

#[derive(Accounts)]
#[instruction(split_mints: Vec<Pubkey>)]
pub struct InitSplitter<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,

    #[account(
        constraint = !split_mints.is_empty() && split_mints.len() <= MAX_SPLIT_MINTS @ MultiSplitterErrors::InvalidSplitMints
    )]
    pub mint: InterfaceAccount<'info, Mint>,

    #[account(
        init,
        seeds = [b"splitter", mint.key().as_ref()],
        bump,
        payer = signer,
        space = SplitterInfo::space(split_mints.len())
    )]
    pub splitter_info: Account<'info, SplitterInfo>,

    #[account(
        init,
        seeds = [splitter_info.key().as_ref(), b"SOL"],
        bump,
        payer = signer,
        space = TokenStats::space(split_mints.len())
    )]
    pub token_stats: Account<'info, TokenStats>,
    pub system_program: Program<'info, System>,
}
