use borsh::{BorshDeserialize, BorshSerialize};
use casino_core::chain::*;
use casino_core::referral::Referrer;
use casino_core::request::{self, Request};
use casino_core::pda;

use crate::state::Config;
use crate::Slots;

/// Places a bet: a receipt for the whole stake, player → house. The settle callback creates the
/// ephemeral `["spin", user]` with its terms copied from the shelf — so the bet exists if and
/// only if it is paid for, and a dropped settle costs nothing and creates nothing.
/// Accounts: [wallet (signer, consents), user, config, house, receipt, ephemeral_vault,
///            magic_program, vault_program, house_ledger, magic_context]
#[derive(BorshDeserialize, BorshSerialize)]
pub struct RequestBet {
    pub machine_id: u64,
    /// A referral code: read only while the player's spin is not linked yet.
    pub referrer: Referrer,
}

impl RequestBet {
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub fn process<'a>(
        &self,
        wallet: &AccountInfo,
        user: &AccountInfo,
        config_account: &AccountInfo,
        house: &AccountInfo,
        receipt_account: &AccountInfo,
        ephemeral_vault: &AccountInfo,
        magic_program: &AccountInfo,
        vault_program: &AccountInfo,
        house_ledger: &AccountInfo,
        magic_context: &AccountInfo,
    ) -> ProgramResult {
        let program_id = &crate::ID;

        let request = Request {
            wallet, user, house, receipt: receipt_account, ephemeral_vault, magic_program,
            vault_program, house_ledger, magic_context,
        };
        request.check::<Slots>()?;
        pda::validate(program_id, config_account, &[b"config"])?;

        let machine = Config::item(config_account, self.machine_id)?;

        // The consenter rides the args so the callback can record it on the spin: the vault is
        // about to prove this key may act for the user, and the round decisions reuse that proof.
        let mut args = Vec::with_capacity(8 + 32 + 32);
        args.extend_from_slice(&self.machine_id.to_le_bytes());
        args.extend_from_slice(wallet.address().as_ref());
        args.extend_from_slice(self.referrer.bytes());

        // The whole stake to the house — no jackpot cut here; the return target lives in the
        // machine itself.
        request.open::<Slots>(
            crate::SlotsInstruction::RESOLVE_BET, &args,
            &[request::to_house(&machine.mint, machine.stake_lamports)],
        )
    }
}
