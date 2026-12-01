use borsh::{BorshDeserialize, BorshSerialize};
use casino_core::chain::*;
use casino_core::crank::Fire;
use casino_core::magicblock::resize_ephemeral_account;
use casino_core::pda;
use casino_core::referral::{self, Referral, LINKS, WRITES};

use crate::constants::{ANALYTICS, HOUSE, HOUSE_SEEDS};
use crate::utils::accounts::require;
use crate::state::analytics::Analytics;
use crate::state::spin::{Spin, SpinStatus};

/// Credits a referrer their cut of a stake: a step of the player's referral crank
/// (`referral::refer_crank`), made when a referred player's stake settled, and refused unless it
/// is that crank's own fire. The amount is the crank's own. A referrer with no spin here is
/// credited nothing, and the house keeps that cut.
///
/// It fires twice. First it looks at the referrer's spin, named read-only: with no such spin the
/// crank closes itself. Otherwise it puts the writing step in its own place (`WRITES`), which
/// credits the spin and closes the crank. So the step that writes the referrer's spin is only
/// ever made for a spin that is there.
///
/// A referrer's spin of any earlier layout is brought to the current one by the writing step,
/// unlinked, so no credit waits on their next bet: one from before referrals grows in place; an
/// older one is rewritten once its bet is collected, keeping the generation. An old one still in
/// play is left alone: the house keeps that cut.
///
/// A credit from a link (`LINKS`) writes the player's spin too, linking it to the referrer's only
/// once that can hold its credits; a player linked to someone else since is left alone, and so is
/// the cut.
/// Accounts: [house (w), spin (the referrer's), analytics (w), player's spin, instructions,
///            crank (w), ephemeral_vault (w), magic_program, hydra]
#[derive(BorshDeserialize, BorshSerialize)]
pub struct CreditReferral {
    pub amount: u64,
    pub flags:  u8,
}

/// Whether `account` is a spin of this program's, of any layout, at its player's address.
pub(crate) fn is_spin(account: &AccountInfo) -> bool {
    if account.data_len() < Spin::SIZE || !account.owned_by(&crate::ID) {
        return false;
    }
    let Ok(spin) = Spin::load(account) else { return false };
    pda::validate(&crate::ID, account, &[b"spin", &spin.user]).is_ok()
}

impl CreditReferral {
    #[inline(always)]
    pub fn process(
        &self,
        house: &AccountInfo,
        spin_account: &AccountInfo,
        analytics_account: &AccountInfo,
        player: &AccountInfo,
        fire: &Fire,
    ) -> ProgramResult {
        require(house, &HOUSE)?;
        require(analytics_account, &ANALYTICS)?;
        let seed = referral::refer_seed(&crate::ID, player.address());
        fire.require(&HOUSE, &seed)?;
        let links = self.flags & LINKS != 0;

        if self.flags & WRITES == 0 {
            let there = is_spin(spin_account)
                && (!links || (player.address() != spin_account.address() && is_spin(player) && Spin::referral(player).is_some()));
            if !there {
                return fire.close(house, HOUSE_SEEDS);
            }
            let write = referral::credit_instruction(
                &crate::ID, &HOUSE, spin_account.address(), &ANALYTICS, crate::SlotsInstruction::CREDIT_REFERRAL,
                self.amount, player.address(), self.flags | WRITES,
            );
            return fire.maker(house, HOUSE_SEEDS).next(&write, seed);
        }

        self.write(house, spin_account, analytics_account, player, fire, links)?;
        fire.close(house, HOUSE_SEEDS)
    }

    fn write(
        &self,
        house: &AccountInfo,
        spin_account: &AccountInfo,
        analytics_account: &AccountInfo,
        player: &AccountInfo,
        fire: &Fire,
        links: bool,
    ) -> ProgramResult {
        if !is_spin(spin_account) {
            return Ok(());
        }
        if Spin::referral(spin_account).is_none() && !bring_up(spin_account, house, analytics_account, fire)? {
            return Ok(());
        }
        if links {
            if player.address() == spin_account.address() || !is_spin(player) {
                return Ok(());
            }
            let Some(mut linked) = Spin::referral(player) else { return Ok(()) };
            if !linked.link(spin_account.address(), unix_timestamp()?, Analytics::referrals(analytics_account)) {
                return Ok(());
            }
            Spin::write_referral(player, &linked)?;
        }
        if self.amount == 0 {
            return Ok(());
        }
        let mut section = Spin::referral(spin_account).ok_or(ProgramError::InvalidAccountData)?;
        referral::credit(&mut section, Analytics::referrals(analytics_account), self.amount);
        Spin::write_referral(spin_account, &section)
    }
}

/// Brings a spin from before referrals to the current layout, unlinked, and counts its player.
/// False for an old layout whose bet is still in play, which only its own next bet may change.
fn bring_up(spin_account: &AccountInfo, house: &AccountInfo, analytics_account: &AccountInfo, fire: &Fire) -> Result<bool, ProgramError> {
    let in_place = spin_account.data_len() == Spin::PERSISTENT_SIZE;
    if !in_place && Spin::load(spin_account)?.status != SpinStatus::Collected as u64 {
        return Ok(false);
    }
    let generation = (!in_place).then(|| Spin::generation(spin_account).unwrap_or(0));
    resize_ephemeral_account(house, spin_account, fire.vault, fire.magic_program, Spin::OBSERVED_SIZE as u32, &[HOUSE_SEEDS])?;
    {
        // An old layout's terms are of another shape; its bet is collected, and its next bet
        // prints the machine's terms afresh.
        let mut data = spin_account.try_borrow_mut_data()?;
        data[if in_place { Spin::REFERRAL_AT } else { Spin::SIZE }..].fill(0);
    }
    if let Some(generation) = generation {
        Spin::set_generation(spin_account, generation)?;
    }
    Spin::write_referral(spin_account, &Referral::unlinked())?;
    referral::count_player(Analytics::referrals(analytics_account));
    Ok(true)
}
