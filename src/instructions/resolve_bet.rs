use borsh::{BorshDeserialize, BorshSerialize};
use bytemuck::Zeroable;
use casino_core::chain::*;
use casino_core::magicblock::{create_ephemeral_account, resize_ephemeral_account, EPHEMERAL_VAULT_ID, MEMBER_READ};
use casino_core::permission;
use casino_core::crank::Maker;
use casino_core::quests::Quests;
use casino_core::referral::{self, Referral, Referrer};
use casino_core::{pda, receipt, CoreError};

use crate::constants::{ANALYTICS, HOUSE, HOUSE_SEEDS, PRIVATE_CASINO};
use crate::utils::accounts::require;
use crate::state::analytics::Analytics;
use crate::state::spin::{self, Spin, SpinStatus};
use crate::state::Config;

/// Turns a settled stake into a spin. The seed comes later via `RequestReveal`, so a failed VRF
/// request cannot unwind a bet that is already paid for.
///
/// A linked player's settle, or one that names a referral code, also names the spin's referral
/// crank and Hydra after these: the stake makes the crank that credits its referrer, or finds the
/// one behind the code, from here, so the client never names the referrer's account.
/// Accounts: [receipt, vault_authority (signer), config, house, spin, ephemeral_vault,
///            magic_program, analytics, spin_permission, permission_program, referral crank (w)?, hydra?]
#[derive(BorshDeserialize, BorshSerialize)]
pub struct ResolveBet {
    pub human: Pubkey,
    pub machine_id: u64,
    /// The session key that consented to the receipt — recorded so hold and gamble can accept
    /// its signature. The vault checked it against the user's ledger before settling, which is
    /// the only authorisation this program could not do itself.
    pub consenter: Pubkey,
    /// The referral code the bet named, if any: read only while the spin is not linked.
    pub referrer: Referrer,
}

impl ResolveBet {
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub fn process<'a>(
        &self,
        _receipt_account: &AccountInfo,
        vault_authority: &AccountInfo,
        config_account: &AccountInfo,
        house: &AccountInfo,
        spin_account: &AccountInfo,
        ephemeral_vault: &AccountInfo,
        magic_program: &AccountInfo,
        analytics_account: &AccountInfo,
        spin_permission: &AccountInfo,
        permission_program: &AccountInfo,
        rest: &[AccountInfo],
    ) -> ProgramResult {
        let program_id = &crate::ID;

        if *ephemeral_vault.address() != EPHEMERAL_VAULT_ID {
            return Err(CoreError::InvalidPDA.into());
        }
        pda::validate(program_id, config_account, &[b"config"])?;
        let house_bump = pda::validate(program_id, house, &[b"house"])?;

        receipt::require_callback(vault_authority)?;

        let spin_bump = pda::validate(
            program_id, spin_account, &[b"spin", self.human.as_ref()],
        )?;
        let kept = Spin::referral(spin_account);
        let mut played = Spin::quests(spin_account).unwrap_or_else(Quests::zeroed);
        let (generation, previous_seed) = if spin_account.data_len() == 0 {
            (1, [0; 32])
        } else {
            if !spin_account.owned_by(program_id) { return Err(ProgramError::IllegalOwner); }
            let previous = *Spin::load(spin_account)?;
            if previous.user != self.human.to_bytes() || previous.discriminator != spin::DISCRIMINATOR {
                return Err(CoreError::Unauthorized.into());
            }
            if previous.status != SpinStatus::Collected as u64 { return Err(CoreError::AlreadyInitialized.into()); }
            (Spin::generation(spin_account)?.checked_add(1).ok_or(ProgramError::ArithmeticOverflow)?, previous.seed)
        };

        let terms = *Config::item(config_account, self.machine_id)?;

        // Terms from before machines carried run rules are another shape: that spin is closed and
        // created again. One from before referrals or quests only grows, in place, so its address
        // and the permission keyed to it stay; the house sponsors the difference, as it did the rent.
        if spin_account.data_len() != 0 && spin_account.data_len() < Spin::PERSISTENT_SIZE {
            receipt::close(magic_program, house, spin_account, ephemeral_vault, house_bump)?;
        }
        if spin_account.data_len() == 0 {
            create_ephemeral_account(house, spin_account, ephemeral_vault, magic_program,
                Spin::OBSERVED_SIZE as u32,
                &[&[b"house", &[house_bump]], &[b"spin", self.human.as_ref(), &[spin_bump]]])?;
        } else if spin_account.data_len() != Spin::OBSERVED_SIZE {
            resize_ephemeral_account(house, spin_account, ephemeral_vault, magic_program,
                Spin::OBSERVED_SIZE as u32, &[&[b"house", &[house_bump]]])?;
            spin_account.try_borrow_mut_data()?[Spin::REFERRAL_AT..].fill(0);
        }
        Spin::set_generation(spin_account, generation)?;

        // A spin starts unlinked, whether new or grown from before referrals; only a credit links it.
        let section = kept.unwrap_or_else(Referral::unlinked);
        Spin::write_referral(spin_account, &section)?;

        // This callback only fires on a settled stake, so a bet counted is a bet paid for.
        played.count(unix_timestamp()?);
        Spin::write_quests(spin_account, &played)?;

        {
            let s = Spin::load_mut(spin_account)?;
            s.discriminator = spin::DISCRIMINATOR;
            s.version = spin::VERSION;
            s.user = self.human.to_bytes();
            s.consenter = self.consenter.to_bytes();
            s.machine_id = self.machine_id;
            s.status = SpinStatus::Bought as u64;
            s.round = 0;
            s.hold = 0;
            s.pending = 0;
            s.stops = [0; 8];
            s.seed = previous_seed;
        }
        Spin::write_terms(spin_account, &terms)?;

        permission::upgrade_ephemeral(
            program_id, permission_program, spin_account, &[b"spin", self.human.as_ref(), &[spin_bump]],
            spin_permission, house, &[b"house", &[house_bump]], ephemeral_vault, magic_program,
            spin_members(&self.human), MEMBER_READ,
        )?;

        // This callback only fires on a settled stake, so the count is settled money.
        pda::validate(program_id, analytics_account, &[b"analytics"])?;
        let a = Analytics::load_mut(analytics_account)?;
        a.lamports_in = a.lamports_in.saturating_add(terms.stake_lamports);
        if let Some(slot) = a.bets_placed.get_mut(self.machine_id as usize) {
            casino_core::analytics::count(slot);
        }
        if kept.is_none() {
            referral::count_player(Analytics::referrals(analytics_account));
        }

        // The referrer's credit is owed in lamports, so only a SOL stake earns one; a code still
        // links at no cut.
        let amount = if terms.mint == [0; 32] { referral::cut(terms.stake_lamports) } else { 0 };
        // The spin's referral crank credits the referrer, or finds the one behind a code. It is
        // made whenever the settle names it — the rollup refuses a transaction naming a crank it
        // does not make — and with nobody to credit it closes itself. A settle that does not name
        // it, an older client's, still settles: that stake earns its referrer nothing, and links
        // nobody.
        let refer = referral::refer_crank(program_id, &HOUSE, spin_account.address());
        if let Some(crank) = rest.iter().find(|account| *account.address() == refer) {
            require(house, &HOUSE)?;
            let maker = Maker { sponsor: house, sponsor_seeds: HOUSE_SEEDS, crank, vault: ephemeral_vault, magic_program };
            match (section.referrer(), self.referrer.0) {
                (Some(account), _) if amount > 0 => referral::schedule_credit(
                    program_id, &maker, spin_account.address(), &account, &ANALYTICS,
                    crate::SlotsInstruction::CREDIT_REFERRAL, amount, 0,
                )?,
                (None, Some(code)) => referral::schedule_link(
                    program_id, &maker, &Pubkey::new_from_array(code), spin_account.address(),
                    crate::SlotsInstruction::LINK_REFERRAL, amount,
                )?,
                _ => referral::schedule_link(
                    program_id, &maker, &Pubkey::default(), spin_account.address(), crate::SlotsInstruction::LINK_REFERRAL, 0,
                )?,
            }
        }

        Ok(())
    }
}

pub fn spin_members(human: &Pubkey) -> Vec<Pubkey> {
    permission::ephemeral_members(&[*human, PRIVATE_CASINO])
}
