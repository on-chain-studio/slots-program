use borsh::{BorshDeserialize, BorshSerialize};
use casino_core::chain::*;
use casino_core::magicblock::{resize_ephemeral_account, EPHEMERAL_VAULT_ID};
use casino_core::referral::{self, Referral};
use casino_core::{pda, CoreError};
use pinocchio::sysvars::{clock::Clock, Sysvar};

use crate::constants::ANALYTICS;
use crate::state::analytics::Analytics;
use crate::state::spin::{Spin, SpinStatus};

/// Credits a referrer their cut of a stake: the house's task, scheduled when a referred player's
/// stake settled. Nobody signs it: the spin of the player whose stake it is holds its marker
/// (`Spin::CREDIT_MARK`), and a credit that is not the one the house scheduled does nothing.
///
/// A referrer's spin of any earlier layout is brought to the current one here, unlinked, so no
/// credit waits on their next bet: one from before referrals grows in place; an older one is
/// rewritten once its bet is collected, keeping the generation. A spin gone, or an old one still in play, is left alone: the house keeps that cut.
///
/// A credit from a link also links the player's spin to the referrer's spin, only once that can
/// hold its credits; a player linked to someone else since is left alone, and so is the cut.
/// Accounts: [house, spin (the referrer's), analytics, ephemeral_vault, magic_program,
///            player's spin]
#[derive(BorshDeserialize, BorshSerialize)]
pub struct CreditReferral {
    pub amount: u64,
    pub link:   bool,
}

impl CreditReferral {
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &self,
        house: &AccountInfo,
        spin_account: &AccountInfo,
        analytics_account: &AccountInfo,
        ephemeral_vault: &AccountInfo,
        magic_program: &AccountInfo,
        player: &AccountInfo,
    ) -> ProgramResult {
        let program_id = &crate::ID;
        let house_bump = pda::validate(program_id, house, &[b"house"])?;
        if *analytics_account.address() != ANALYTICS || *ephemeral_vault.address() != EPHEMERAL_VAULT_ID {
            return Err(CoreError::InvalidPDA.into());
        }
        if player.data_len() != Spin::OBSERVED_SIZE || !player.owned_by(program_id) {
            return Ok(());
        }
        let owner = Spin::load(player)?.user;
        pda::validate(program_id, player, &[b"spin", &owner])?;
        if !referral::credit_scheduled(
            program_id, house.address(), spin_account.address(), &ANALYTICS, crate::SlotsInstruction::CREDIT_REFERRAL,
            self.amount, player, self.link, Spin::CREDIT_MARK,
        )? {
            return Ok(());
        }
        if spin_account.data_len() < Spin::SIZE || !spin_account.owned_by(program_id) {
            return Ok(());
        }
        let user = Spin::load(spin_account)?.user;
        pda::validate(program_id, spin_account, &[b"spin", &user])?;
        if Spin::referral(spin_account).is_none()
            && !bring_up(spin_account, house, house_bump, analytics_account, ephemeral_vault, magic_program)?
        {
            return Ok(());
        }

        if self.link {
            if player.address() == spin_account.address() {
                return Ok(());
            }
            let Some(mut linked) = Spin::referral(player) else { return Ok(()) };
            if !linked.link(spin_account.address(), Clock::get()?.unix_timestamp, Analytics::referrals(analytics_account)) {
                return Ok(());
            }
            Spin::write_referral(player, &linked)?;
            if self.amount == 0 {
                return Ok(());
            }
        }

        let mut section = Spin::referral(spin_account).ok_or(ProgramError::InvalidAccountData)?;
        referral::credit(&mut section, Analytics::referrals(analytics_account), self.amount);
        Spin::write_referral(spin_account, &section)
    }
}

/// Brings a spin from before referrals to the current layout, unlinked, and counts its player.
/// False for an old layout whose bet is still in play, which only its own next bet may change.
fn bring_up(
    spin_account: &AccountInfo,
    house: &AccountInfo,
    house_bump: u8,
    analytics_account: &AccountInfo,
    ephemeral_vault: &AccountInfo,
    magic_program: &AccountInfo,
) -> Result<bool, ProgramError> {
    let in_place = spin_account.data_len() == Spin::PERSISTENT_SIZE;
    if !in_place && Spin::load(spin_account)?.status != SpinStatus::Collected as u64 {
        return Ok(false);
    }
    let generation = (!in_place).then(|| Spin::generation(spin_account).unwrap_or(0));
    resize_ephemeral_account(house, spin_account, ephemeral_vault, magic_program,
        Spin::OBSERVED_SIZE as u32, &[&[b"house", &[house_bump]]])?;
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
