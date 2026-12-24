use anchor_lang::prelude::*;

use crate::errors::MultiSplitterErrors;
use crate::state::{AccessGrant, SplitterInfo, ACCESS_GRANT_SEED, VALID_SCOPE_MASK};

/// Validates parameters for issuing or renewing a Solana-native `AccessGrant` companion PDA.
pub fn validate_grant_params(
    splitter_key: Pubkey,
    buyer: Pubkey,
    scope_mask: u64,
    expires_at: i64,
    now_ts: i64,
) -> Result<()> {
    require!(
        buyer != Pubkey::default() && buyer != splitter_key,
        MultiSplitterErrors::InvalidBuyer
    );
    require!(
        scope_mask > 0 && (scope_mask & !VALID_SCOPE_MASK) == 0,
        MultiSplitterErrors::InvalidAccessScope
    );
    require!(expires_at > now_ts, MultiSplitterErrors::InvalidGrantExpiry);
    Ok(())
}

/// Evaluates whether an `AccessGrant` record grants the requested scope bitmask at `now_ts`.
pub fn is_access_grant_active(
    grant: &AccessGrant,
    splitter_key: Pubkey,
    buyer_key: Pubkey,
    required_scope_mask: u64,
    now_ts: i64,
) -> Result<bool> {
    require_keys_eq!(grant.splitter, splitter_key, MultiSplitterErrors::InvalidAccessGrantAccount);
    require_keys_eq!(grant.buyer, buyer_key, MultiSplitterErrors::InvalidAccessGrantAccount);

    if grant.revoked || now_ts >= grant.expires_at {
        return Ok(false);
    }
    if required_scope_mask == 0 {
        return Ok(false);
    }
    Ok((grant.scope_mask & required_scope_mask) == required_scope_mask)
}

/// Records or renews a Solana-native `AccessGrant` companion PDA for `buyer`.
///
/// # Settlement Note
/// `paid_usdc_base_units` is an **owner-attested off-chain USDC settlement** amount supplied by
/// `splitter_info.owner`. This instruction does **not** transfer SPL USDC on-chain or verify
/// splitter vault inflow; consumers requiring trustless on-chain payment proof must verify the
/// corresponding USDC transfer transaction independently.
pub fn grant_access(
    ctx: Context<GrantAccess>,
    buyer: Pubkey,
    scope_mask: u64,
    expires_at: i64,
    paid_usdc_base_units: u64,
) -> Result<()> {
    let splitter = &ctx.accounts.splitter_info;
    require_keys_eq!(splitter.owner, ctx.accounts.signer.key(), MultiSplitterErrors::Unauthorized);

    let splitter_key = splitter.key();
    let now_ts = Clock::get()?.unix_timestamp;
    validate_grant_params(splitter_key, buyer, scope_mask, expires_at, now_ts)?;

    let grant = &mut ctx.accounts.access_grant;
    grant.splitter = splitter_key;
    grant.buyer = buyer;
    grant.scope_mask = scope_mask;
    grant.granted_at = now_ts;
    grant.expires_at = expires_at;
    grant.paid_usdc_base_units = paid_usdc_base_units;
    grant.revoked = false;
    grant.nonce = grant.nonce.checked_add(1).ok_or(MultiSplitterErrors::MathOverflow)?;
    grant.bump = ctx.bumps.access_grant;

    emit!(AccessGranted {
        splitter: splitter_key,
        buyer,
        scope_mask,
        expires_at,
        paid_usdc_base_units,
        nonce: grant.nonce,
    });
    Ok(())
}

pub fn revoke_access(ctx: Context<RevokeAccess>, buyer: Pubkey) -> Result<()> {
    let splitter = &ctx.accounts.splitter_info;
    let signer_key = ctx.accounts.signer.key();
    require!(
        signer_key == splitter.owner || signer_key == buyer,
        MultiSplitterErrors::Unauthorized
    );

    let splitter_key = splitter.key();
    let grant = &mut ctx.accounts.access_grant;
    require_keys_eq!(grant.splitter, splitter_key, MultiSplitterErrors::InvalidAccessGrantAccount);
    require_keys_eq!(grant.buyer, buyer, MultiSplitterErrors::InvalidAccessGrantAccount);

    grant.revoked = true;

    emit!(AccessRevoked {
        splitter: splitter_key,
        buyer,
        revoked_by: signer_key,
        nonce: grant.nonce,
    });
    Ok(())
}

#[derive(Accounts)]
#[instruction(buyer: Pubkey)]
pub struct GrantAccess<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,
    pub splitter_info: Account<'info, SplitterInfo>,
    #[account(
        init_if_needed,
        payer = signer,
        space = AccessGrant::SPACE,
        seeds = [ACCESS_GRANT_SEED, splitter_info.key().as_ref(), buyer.as_ref()],
        bump
    )]
    pub access_grant: Account<'info, AccessGrant>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
#[instruction(buyer: Pubkey)]
pub struct RevokeAccess<'info> {
    pub signer: Signer<'info>,
    pub splitter_info: Account<'info, SplitterInfo>,
    #[account(
        mut,
        seeds = [ACCESS_GRANT_SEED, splitter_info.key().as_ref(), buyer.as_ref()],
        bump
    )]
    pub access_grant: Account<'info, AccessGrant>,
}

#[event]
pub struct AccessGranted {
    pub splitter: Pubkey,
    pub buyer: Pubkey,
    pub scope_mask: u64,
    pub expires_at: i64,
    /// Owner-attested off-chain USDC settlement amount in 6-decimal base units (not verified by on-chain transfer CPI).
    pub paid_usdc_base_units: u64,
    pub nonce: u64,
}

#[event]
pub struct AccessRevoked {
    pub splitter: Pubkey,
    pub buyer: Pubkey,
    pub revoked_by: Pubkey,
    pub nonce: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{SCOPE_COMPUTE, SCOPE_DECRYPT_ENVELOPE, SCOPE_QUERY, SCOPE_READ};

    #[test]
    fn validates_grant_params_and_rejects_invalid_inputs() {
        let splitter = Pubkey::new_unique();
        let buyer = Pubkey::new_unique();
        let now = 1_765_000_000i64;

        assert!(validate_grant_params(splitter, buyer, SCOPE_READ | SCOPE_QUERY, now + 3600, now).is_ok());
        assert!(validate_grant_params(splitter, Pubkey::default(), SCOPE_READ, now + 3600, now).is_err());
        assert!(validate_grant_params(splitter, splitter, SCOPE_READ, now + 3600, now).is_err());
        assert!(validate_grant_params(splitter, buyer, 0, now + 3600, now).is_err());
        assert!(validate_grant_params(splitter, buyer, 1u64 << 63, now + 3600, now).is_err());
        assert!(validate_grant_params(splitter, buyer, SCOPE_READ, now, now).is_err());
        assert!(validate_grant_params(splitter, buyer, SCOPE_READ, now - 10, now).is_err());
    }

    #[test]
    fn evaluates_scope_expiry_revocation_and_account_bindings() {
        let splitter = Pubkey::new_unique();
        let other_splitter = Pubkey::new_unique();
        let buyer = Pubkey::new_unique();
        let other_buyer = Pubkey::new_unique();
        let now = 1_765_000_000i64;

        let mut grant = AccessGrant {
            splitter,
            buyer,
            scope_mask: SCOPE_READ | SCOPE_QUERY | SCOPE_DECRYPT_ENVELOPE,
            granted_at: now,
            expires_at: now + 600,
            paid_usdc_base_units: 250_000,
            revoked: false,
            nonce: 1,
            bump: 254,
        };

        assert_eq!(AccessGrant::SPACE, 114);
        assert!(is_access_grant_active(&grant, splitter, buyer, SCOPE_QUERY, now).unwrap());
        assert!(is_access_grant_active(&grant, splitter, buyer, SCOPE_READ | SCOPE_DECRYPT_ENVELOPE, now + 599).unwrap());
        assert!(!is_access_grant_active(&grant, splitter, buyer, SCOPE_COMPUTE, now).unwrap());
        assert!(!is_access_grant_active(&grant, splitter, buyer, 0, now).unwrap());

        // Exact expiry boundary fails closed
        assert!(!is_access_grant_active(&grant, splitter, buyer, SCOPE_QUERY, now + 600).unwrap());

        // Revoked grant fails closed
        grant.revoked = true;
        assert!(!is_access_grant_active(&grant, splitter, buyer, SCOPE_QUERY, now).unwrap());

        // Wrong splitter or buyer rejected with Err
        grant.revoked = false;
        assert!(is_access_grant_active(&grant, other_splitter, buyer, SCOPE_QUERY, now).is_err());
        assert!(is_access_grant_active(&grant, splitter, other_buyer, SCOPE_QUERY, now).is_err());
    }

    #[test]
    fn nonce_increments_monotonically_and_rejects_overflow() {
        let mut grant = AccessGrant::default();
        grant.nonce = grant.nonce.checked_add(1).unwrap();
        assert_eq!(grant.nonce, 1);
        grant.nonce = grant.nonce.checked_add(1).unwrap();
        assert_eq!(grant.nonce, 2);
        grant.nonce = u64::MAX;
        assert!(grant.nonce.checked_add(1).is_none());
    }
}
