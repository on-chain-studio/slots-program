use borsh::{BorshDeserialize, BorshSerialize};
use casino_core::chain::*;
use casino_core::crank::{self, Fire, Maker};
use casino_core::ids::VAULT_PROGRAM;
use casino_core::{pda, vault};

use crate::constants::{ANALYTICS, HOUSE, HOUSE_LEDGER, HOUSE_SEEDS};
use crate::instructions::request_collect::payout;
use crate::state::analytics::Analytics;
use crate::state::spin::{Spin, SpinStatus};
use crate::utils::accounts::require;

/// The house paying a spin it was asked to collect, by itself: a `settle` from the house's ledger
/// to the player's, signed by the house — a credit needs no consent from the side credited — and
/// the spin marked collected. A loss moves nothing and is collected all the same. It is the fire
/// of the spin's payout crank (`crank`), which `ScheduleCollect` makes, and is refused unless it
/// is that crank's own fire; so whoever asked, the payout names ledgers no client transaction
/// could. Paying the spin closes the crank.
///
/// Pays only the grid that was asked for: the spin's generation and round as `ScheduleCollect`
/// saw them. Its fire must not find a newer grid — the player's next bet, or a decision taken
/// after asking — and pay it unasked: anything but that grid still rolled closes the crank and
/// nothing else.
///
/// A fire that cannot run — the player's ledger is not on the rollup — leaves the crank where it
/// is and the spin rolled: the next ask puts a new crank in its place.
/// Accounts: [house (w), house_ledger (w), spin (w), player_ledger (w), vault_program,
///            analytics (w), instructions, crank (w), ephemeral_vault (w), magic_program, hydra]
#[derive(BorshDeserialize, BorshSerialize)]
pub struct PayCollect {
    pub generation: u64,
    pub round: u64,
}

impl PayCollect {
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &self,
        house: &AccountInfo,
        house_ledger: &AccountInfo,
        spin_account: &AccountInfo,
        player_ledger: &AccountInfo,
        vault_program: &AccountInfo,
        analytics_account: &AccountInfo,
        fire: &Fire,
    ) -> ProgramResult {
        let program_id = &crate::ID;
        require(house, &HOUSE)?;
        fire.require(&HOUSE, &seed(spin_account.address()))?;
        require(house_ledger, &HOUSE_LEDGER)?;
        require(analytics_account, &ANALYTICS)?;
        require(vault_program, &VAULT_PROGRAM)?;

        if spin_account.data_len() == 0 || !spin_account.owned_by(program_id) || Spin::generation(spin_account)? != self.generation {
            return fire.close(house, HOUSE_SEEDS);
        }
        let terms = *Spin::terms(spin_account)?;
        let (user, machine_id, amount) = {
            let spin = Spin::load(spin_account)?;
            if spin.status != SpinStatus::Rolled as u64 || spin.round != self.round {
                return fire.close(house, HOUSE_SEEDS);
            }
            (Pubkey::new_from_array(spin.user), spin.machine_id, payout(spin, &terms)?)
        };
        pda::validate(program_id, spin_account, &[b"spin", user.as_ref()])?;
        require(player_ledger, &vault::ledger(&user))?;

        if amount > 0 {
            vault::settle(
                vault_program, house_ledger, player_ledger, house, house, house.address(),
                HOUSE_SEEDS, &Pubkey::new_from_array(terms.mint), amount,
            )?;
        }
        let a = Analytics::load_mut(analytics_account)?;
        if amount > 0 {
            casino_core::analytics::record_payout(&mut a.payouts, &terms.mint, amount);
        }
        if let Some(slot) = a.bets_collected.get_mut(machine_id as usize) {
            casino_core::analytics::count(slot);
        }

        Spin::load_mut(spin_account)?.status = SpinStatus::Collected as u64;
        fire.close(house, HOUSE_SEEDS)
    }
}

/// The seed of a spin's payout crank: one per spin, so a newer ask replaces one that could not
/// fire.
pub fn seed(spin: &Pubkey) -> [u8; 32] {
    crank::seed(&[b"collect", spin.as_ref()])
}

/// Where a spin's payout crank lives.
pub fn crank(spin: &Pubkey) -> Pubkey {
    crank::address(&HOUSE, &seed(spin))
}

/// The `PayCollect` that pays `user`'s spin for the grid at `generation` and `round`.
pub fn instruction(spin: &Pubkey, user: &Pubkey, generation: u64, round: u64) -> Instruction {
    let mut data = crate::SlotsInstruction::PAY_COLLECT.to_le_bytes().to_vec();
    data.extend_from_slice(&generation.to_le_bytes());
    data.extend_from_slice(&round.to_le_bytes());
    let mut accounts = vec![
        AccountMeta::new(HOUSE, false),
        AccountMeta::new(HOUSE_LEDGER, false),
        AccountMeta::new(*spin, false),
        AccountMeta::new(vault::ledger(user), false),
        AccountMeta::new_readonly(VAULT_PROGRAM, false),
        AccountMeta::new(ANALYTICS, false),
    ];
    accounts.extend(crank::tail(&HOUSE, &seed(spin)));
    Instruction { program_id: crate::ID, accounts, data }
}

/// Makes the spin's payout crank, fired once, in the next slot, in place of whatever crank is
/// there.
pub fn schedule(maker: &Maker, spin: &Pubkey, user: &Pubkey, generation: u64, round: u64) -> ProgramResult {
    maker.next(&instruction(spin, user, generation, round), seed(spin))
}
