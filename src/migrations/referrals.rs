//! Spins made before referrals. All of it is here: once no spin from before is left, this file
//! and what names it go.

use casino_core::chain::*;
use casino_core::magicblock::resize_ephemeral_account;
use casino_core::play::Referred;
use casino_core::referral::{self, Referral};

use crate::constants::HOUSE_SEEDS;
use crate::state::analytics::Analytics;
use crate::state::spin::{Spin, SpinStatus};

/// Brings a referrer's spin from before referrals to the current layout, unlinked, and counts its
/// player, so no credit waits on their next bet: one from just before grows in place; an older
/// one is rewritten once its bet is collected, keeping the generation. False for an old layout
/// whose bet is still in play, which only its own next bet may change.
pub fn bring_up(
    spin_account: &AccountInfo,
    house: &AccountInfo,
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
        Spin::OBSERVED_SIZE as u32, &[HOUSE_SEEDS])?;
    {
        // An old layout's terms are of another shape; its bet is collected, and its next bet
        // prints the machine's terms afresh.
        let mut data = spin_account.try_borrow_mut_data()?;
        data[if in_place { Spin::REFERRAL_AT } else { Spin::SIZE }..].fill(0);
    }
    Spin::stamp(spin_account)?;
    if let Some(generation) = generation {
        Spin::set_generation(spin_account, generation)?;
    }
    Spin::write_referral(spin_account, &Referral::unlinked())?;
    referral::count_player(Analytics::referrals(analytics_account));
    Ok(true)
}
