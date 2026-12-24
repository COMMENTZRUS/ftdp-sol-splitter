import * as anchor from "@coral-xyz/anchor";
import { BN, Program } from "@coral-xyz/anchor";
import { MultiSplitterSolana } from "../target/types/multi_splitter_solana";

const web3 = anchor.web3

/** Seed prefix matching `state/access_grant.rs` and `@ftdp/sdk`. */
export const ACCESS_GRANT_SEED = "access_grant";

/** Scope bitmask constants matching `state/access_grant.rs` and `@ftdp/sdk`. */
export const ACCESS_SCOPE = {
    READ: 1 << 0,
    QUERY: 1 << 1,
    STREAM: 1 << 2,
    COMPUTE: 1 << 3,
    DECRYPT_ENVELOPE: 1 << 4,
    DELEGATE: 1 << 5,
} as const;

type NumericArg = BN | number | string;

function toBn(value: NumericArg): BN {
    return BN.isBN(value) ? value : new BN(value.toString());
}

//all accounts needed to get user bal

class MultiSplitterClient {
    public program: Program<MultiSplitterSolana>
    public splitterInfoPda: anchor.web3.PublicKey
    public signer: anchor.web3.PublicKey

    constructor(program: Program<MultiSplitterSolana>, splitterInfoPda: anchor.web3.PublicKey, signer: anchor.web3.PublicKey) {
        this.program = program
        this.splitterInfoPda = splitterInfoPda
        this.signer = signer
    }


    public async accountsInitialize() {
        return {
            signer: this.signer,
            splitterInfo: this.splitterInfoPda,
            solTokenStats: await this.solPda(),
            systemProgram: anchor.web3.SystemProgram.programId,
        }
    }
    public async accountsAddModifyUser(user: anchor.web3.PublicKey) {
        return {
            ... await this.accountsInitialize(),
            userInfo: await this.userPda(user),
            solBalanceInfo: await this.solBalPda(user),
        }
    }

    public async accountsModifyShares(user: anchor.web3.PublicKey) {
        return {
            signer: this.signer,
            splitterInfo: this.splitterInfoPda,
            solTokenStats: await this.solPda(),
            userInfo: await this.userPda(user),
            solBalanceInfo: await this.solBalPda(user),
        }
    }
    
    public async accountsTransferOwnership() {
        return {
            signer: this.signer,
            splitterInfo: this.splitterInfoPda,
            pendingAdmin: await this.pendingAdminPda(),
        }
    }

    public async accountsReleaseUnallocated() {
        return {
            signer: this.signer,
            splitterInfo: this.splitterInfoPda,
            solTokenStats: await this.solPda(),
        }
    }

    public async accountsSweepUnallocated() {
        return {
            signer: this.signer,
            splitterInfo: this.splitterInfoPda,
            solTokenStats: await this.solPda(),
        }
    }

    public async pendingAdminPda() {
        const [pda,] = await web3.PublicKey.findProgramAddressSync(
            [Buffer.from("pending_admin"), this.splitterInfoPda.toBuffer()],
            this.program.programId
        );
        return pda
    }

    public async accountsProposeAdmin() {
        return {
            signer: this.signer,
            splitterInfo: this.splitterInfoPda,
            pendingAdmin: await this.pendingAdminPda(),
            systemProgram: anchor.web3.SystemProgram.programId,
        }
    }

    public async accountsAcceptAdmin() {
        return {
            pendingAdminSigner: this.signer,
            splitterInfo: this.splitterInfoPda,
            pendingAdmin: await this.pendingAdminPda(),
        }
    }

    public async accountsCancelAdminTransfer() {
        return {
            signer: this.signer,
            splitterInfo: this.splitterInfoPda,
            pendingAdmin: await this.pendingAdminPda(),
        }
    }

    public async beneficiaryPda(user: anchor.web3.PublicKey) {
        const [pda,] = await web3.PublicKey.findProgramAddressSync(
            [Buffer.from("beneficiary"), this.splitterInfoPda.toBuffer(), user.toBuffer()],
            this.program.programId
        );
        return pda
    }

    public async accountsSetBeneficiary(user: anchor.web3.PublicKey = this.signer) {
        return {
            signer: user,
            splitterInfo: this.splitterInfoPda,
            userInfo: await this.userPda(user),
            userBeneficiary: await this.beneficiaryPda(user),
            systemProgram: anchor.web3.SystemProgram.programId,
        }
    }

    /** Derives the companion `AccessGrant` PDA matching `state/access_grant.rs` and `@ftdp/sdk`. */
    public accessGrantPda(buyer: anchor.web3.PublicKey): anchor.web3.PublicKey {
        const [pda] = web3.PublicKey.findProgramAddressSync(
            [Buffer.from(ACCESS_GRANT_SEED, "utf8"), this.splitterInfoPda.toBuffer(), buyer.toBuffer()],
            this.program.programId
        );
        return pda;
    }

    public async accessGrantInfo(buyer: anchor.web3.PublicKey) {
        return this.program.account.accessGrant.fetch(this.accessGrantPda(buyer));
    }

    public accountsGrantAccess(buyer: anchor.web3.PublicKey) {
        return {
            signer: this.signer,
            splitterInfo: this.splitterInfoPda,
            accessGrant: this.accessGrantPda(buyer),
            systemProgram: anchor.web3.SystemProgram.programId,
        };
    }

    public accountsRevokeAccess(buyer: anchor.web3.PublicKey, signer: anchor.web3.PublicKey = this.signer) {
        return {
            signer,
            splitterInfo: this.splitterInfoPda,
            accessGrant: this.accessGrantPda(buyer),
        };
    }

    /**
     * Grants or renews an `AccessGrant` companion PDA for `buyer`.
     * Note: `paidUsdcBaseUnits` is an owner-attested off-chain USDC settlement amount
     * (no on-chain SPL USDC transfer is executed or verified by `grant_access`).
     */
    public async grantAccess(
        buyer: anchor.web3.PublicKey,
        scopeMask: NumericArg,
        expiresAt: NumericArg,
        paidUsdcBaseUnits: NumericArg
    ): Promise<string> {
        return this.program.methods
            .grantAccess(buyer, toBn(scopeMask), toBn(expiresAt), toBn(paidUsdcBaseUnits))
            .accounts(this.accountsGrantAccess(buyer))
            .rpc();
    }

    public async revokeAccess(
        buyer: anchor.web3.PublicKey,
        signer: anchor.web3.PublicKey = this.signer
    ): Promise<string> {
        return this.program.methods
            .revokeAccess(buyer)
            .accounts(this.accountsRevokeAccess(buyer, signer))
            .rpc();
    }

    public async accountsWithdraw(user: anchor.web3.PublicKey, signer: anchor.web3.PublicKey = user) {
        return {
            signer,
            splitterInfo: this.splitterInfoPda,
            solTokenStats: await this.solPda(),
            userInfo: await this.userPda(user),
            solBalanceInfo: await this.solBalPda(user),
            user,
        }
    }
    public async splitterInfo() {
        return await this.program.account.splitterInfo.fetch(this.splitterInfoPda)
    }
    public async solPda() {
        const [solInfoPda,] = await web3.PublicKey.findProgramAddressSync([this.splitterInfoPda.toBuffer(), Buffer.from("SOL")], this.program.programId);
        return solInfoPda
    }

    public async solInfo() {
        return this.program.account.tokenStats.fetch(await this.solPda())
    }

    public async solBalPda(user: anchor.web3.PublicKey) {
        const [balInfoPda,] = await web3.PublicKey.findProgramAddressSync([this.splitterInfoPda.toBuffer(), user.toBuffer(), Buffer.from("SOL")], this.program.programId);
        return balInfoPda
    }

    public async solBalInfo(user: anchor.web3.PublicKey) {
        return this.program.account.balanceInfo.fetch(await this.solBalPda(user))
    }

    public async userPda(user: anchor.web3.PublicKey) {
        const [userInfoPda,] = await web3.PublicKey.findProgramAddressSync([this.splitterInfoPda.toBuffer(), user.toBuffer()], this.program.programId);
        return userInfoPda
    }


    /*
      0 means user accounts created and 0 shares
      -1 means user accounts not created
    */
    public async getShares(user: anchor.web3.PublicKey) {
        return this.userInfo(user).then((info) => {
            return info.shares
        }).catch((reason: unknown) => {
            const msg = reason instanceof Error ? reason.message : String(reason);
            if (/account does not exist|could not find account|has no data/i.test(msg)) {
                return new BN(-1);
            }
            throw reason;
        })
    }

    public async userInfo(user: anchor.web3.PublicKey) {
        return this.program.account.userInfo.fetch(await this.userPda(user))
    }

    public async allInfo(user: anchor.web3.PublicKey) {
        const splitterInfo = await this.splitterInfo()
        const solInfo = await this.solInfo()
        const balInfo = await this.solBalInfo(user)
        const userInfo = await this.userInfo(user)
        return { splitterInfo, solInfo, balInfo, userInfo }
    }


    public async getBalance(user: anchor.web3.PublicKey) {
        const a = await this.allInfo(user)
        const RPS_PRECISION = new BN("1000000000000000000")
        const payoutMint: anchor.web3.PublicKey = a.splitterInfo.payoutMint

        let currentBalance: BN
        if (payoutMint.equals(web3.PublicKey.default)) {
            const lamports = await this.program.provider.connection.getBalance(this.splitterInfoPda)
            const net = new BN(lamports).sub(a.splitterInfo.initialLamports)
            currentBalance = net.isNeg() ? new BN(0) : net
        } else {
            const TOKEN_PROGRAM_ID = new web3.PublicKey("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")
            const ASSOCIATED_TOKEN_PROGRAM_ID = new web3.PublicKey("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
            const [vaultAta] = web3.PublicKey.findProgramAddressSync(
                [this.splitterInfoPda.toBuffer(), TOKEN_PROGRAM_ID.toBuffer(), payoutMint.toBuffer()],
                ASSOCIATED_TOKEN_PROGRAM_ID
            )
            const acct = await this.program.provider.connection.getAccountInfo(vaultAta)
            if (!acct || acct.data.length < 72) {
                currentBalance = new BN(0)
            } else {
                currentBalance = new BN(acct.data.subarray(64, 72), "le")
            }
        }

        const totalReceived = currentBalance.add(a.solInfo.totalWithdrawn)
        const unaccountedRaw = totalReceived.sub(a.solInfo.lastRecordedTotalReceived)
        const unaccountedTokens = unaccountedRaw.isNeg() ? new BN(0) : unaccountedRaw

        let rps = new BN(a.solInfo.lastRecordedRps.toString())
        if (!a.splitterInfo.totalShares.eqn(0)) {
            const deltaRps = unaccountedTokens.mul(RPS_PRECISION).div(a.splitterInfo.totalShares)
            rps = rps.add(deltaRps)
        }

        const userRps = new BN(a.balInfo.rpsAtLastShareChange.toString())
        const rpsDiff = rps.sub(userRps)
        const unrecordedAllotment = rpsDiff.isNeg()
            ? new BN(0)
            : a.userInfo.shares.mul(rpsDiff).div(RPS_PRECISION)
        const totalAllotment = unrecordedAllotment.add(a.balInfo.accrual)
        const available = totalAllotment.sub(a.balInfo.withdrawn)
        return available.isNeg() ? new BN(0) : available
    }

    public async debugInfo(user: anchor.web3.PublicKey) {
        const a = await this.allInfo(user)
        const bal = await this.getBalance(user)
        console.log(`debugInfo ${user}: lamports ${await this.program.provider.connection.getBalance(user)} splitterBal ${bal}:\n ${JSON.stringify(a, null, 2)}`)
    }

}

export default MultiSplitterClient