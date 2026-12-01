use borsh::{BorshDeserialize, BorshSerialize};
use casino_core::chain::*;
use casino_core::crank::Maker;
use casino_core::magicblock::EPHEMERAL_VAULT_ID;
use casino_core::{pda, CoreError};

use crate::constants::{HOUSE, HOUSE_SEEDS};
use crate::error::GameError;
use crate::instructions::pay_collect;
use crate::instructions::request_collect::{deciding, payout};
use crate::state::spin::{Spin, SpinStatus};
use crate::utils::accounts::require;

/// Asks the house to pay the finished spin: makes the spin's payout crank (`pay_collect::crank`),
/// whose `PayCollect` pays it in the next slot, marks it collected and closes the crank. On a hold
/// machine it also works mid-sequence, since collecting grid N equals holding every reel and
/// respinning, so stopping early forfeits nothing.
///
/// Names no ledger, so anyone's transaction or program may send it. Who may ask is the only
/// check: while a round decision is open, the player or the session key that consented to the
/// bet; once nothing is left to decide, anyone.
///
/// A payout that cannot be made — the player's ledger is not on the rollup — leaves its crank
/// where it is and the spin rolled: the spin is the record of what is owed, and the next ask puts
/// a new crank in the old one's place. The crank is made even for a spin already collected, where
/// it closes itself: the rollup refuses a transaction naming a crank it does not make.
///
/// Instruction 27, beside `RequestCollect` (22), the receipt-based collect every released client
/// sends: both price the spin by `payout`, both refuse a stranger by `deciding`.
/// Accounts: [collector (signer), user, house (w), spin, crank (w), ephemeral_vault (w),
///            magic_program, hydra]
#[derive(BorshDeserialize, BorshSerialize)]
pub struct ScheduleCollect;

impl ScheduleCollect {
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &self,
        collector: &AccountInfo,
        user: &AccountInfo,
        house: &AccountInfo,
        spin_account: &AccountInfo,
        crank: &AccountInfo,
        ephemeral_vault: &AccountInfo,
        magic_program: &AccountInfo,
    ) -> ProgramResult {
        let program_id = &crate::ID;
        if !collector.is_signer() {
            return Err(ProgramError::MissingRequiredSignature);
        }
        require(house, &HOUSE)?;
        require(ephemeral_vault, &EPHEMERAL_VAULT_ID)?;
        require(crank, &pay_collect::crank(spin_account.address()))?;

        let terms = *Spin::terms(spin_account)?;
        let (generation, round) = {
            let spin = Spin::load(spin_account)?;
            if spin.user != user.address().to_bytes() {
                return Err(CoreError::Unauthorized.into());
            }
            pda::validate(program_id, spin_account, &[b"spin", user.address().as_ref()])?;
            if spin.status != SpinStatus::Rolled as u64 && spin.status != SpinStatus::Collected as u64 {
                return Err(GameError::NotRolled.into());
            }
            // While a round decision is still open only the player may collect. Otherwise a
            // stranger could force-settle the current grid and rob the player of their remaining
            // respins or ladder climbs.
            let asker = collector.address().to_bytes();
            if spin.status == SpinStatus::Rolled as u64
                && deciding(spin, &terms, payout(spin, &terms)?)
                && asker != spin.user
                && asker != spin.consenter
            {
                return Err(CoreError::Unauthorized.into());
            }
            (Spin::generation(spin_account)?, spin.round)
        };

        let maker = Maker { sponsor: house, sponsor_seeds: HOUSE_SEEDS, crank, vault: ephemeral_vault, magic_program };
        pay_collect::schedule(&maker, spin_account.address(), user.address(), generation, round)
    }
}
