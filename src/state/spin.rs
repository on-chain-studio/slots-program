use bytemuck::{Pod, Zeroable};
use casino_core::chain::*;
use casino_core::marker;
use casino_core::observe;
use casino_core::play::{Play, Quested, Referred};
use casino_core::quests::{self, Quests};
use casino_core::referral::{self, Referral};

use crate::constants::PRIVATE_CASINO;
use crate::error::GameError;
use crate::migrations::{referrals, unversioned};
use crate::state::analytics::Analytics;
use crate::state::config::{MachineConfig, MAX_REELS};
use crate::Slots;

pub const DISCRIMINATOR: u64 = 3;
/// The layout's number: every change to what a spin account holds raises it. A spin that says
/// [`unversioned::VERSION`] is from before that was kept, and is told apart by its size there.
pub const VERSION:       u64 = 2;

#[repr(u64)]
#[derive(Clone, Copy, PartialEq)]
pub enum SpinStatus {
    /// Paid, and waiting for this round's randomness to be asked for.
    Bought    = 0,
    /// The VRF has been asked. A dropped callback is re-fired from here.
    Requested = 1,
    /// The seed has landed and has not been applied yet. What the client renders from.
    Rolled    = 2,
    Collected = 3,
}

/// `["spin", user]` — reusable bet state. Collection retains the resolved result.
///
/// Carries its own `terms`, copied from the shelf at purchase, so a rebalance cannot rewrite a
/// bet someone already owns. After the terms come the generation, the player's [`Referral`] and
/// [`Quests`] sections and then, last, room for the casino floor's trailer, kept empty here so a
/// spin ends as it does where the floor runs: `[Spin][terms][generation][referral][quests][trailer]`.
#[repr(C)]
#[derive(Pod, Zeroable, Clone, Copy)]
pub struct Spin {
    pub discriminator: u64,
    pub version:       u64,
    pub user:          [u8; 32],
    /// The key that last proved it may act for this user: the one that consented to the buying
    /// receipt, which the vault checked when the stake settled, or one a later decision checked
    /// against the session store. It stays good for the whole spin (`casino_core::guard::acts_for`).
    pub consenter:     [u8; 32],
    pub machine_id:    u64,
    pub status:        u64,
    /// Grids resolved so far (hold), or rungs climbed (gamble). Round 0 has no stops yet.
    pub round:         u64,
    /// The hold mask committed for the *pending* seed. Committed before that seed is asked for,
    /// which is the whole reason a respin cannot be chosen with the next grid already known.
    pub hold:          u64,
    /// Lamports riding on the ladder. Zero until a base win is put at risk.
    pub pending:       u64,
    /// Where each reel came to rest. Only `reel_count` entries are meaningful.
    pub stops:         [u8; 8],
    /// This round's randomness, unapplied. Zero once it has been folded into `stops`.
    pub seed:          [u8; 32],
}

impl Spin {
    pub const SIZE: usize = size_of::<Self>();

    /// A bet placed with its terms printed after it.
    pub const WITH_TERMS: usize = Self::SIZE + size_of::<MachineConfig>();
    pub const PERSISTENT_SIZE: usize = Self::WITH_TERMS + 8;
    /// Where the referral section sits: after the generation, before the floor's trailer.
    pub const REFERRAL_AT: usize = Self::PERSISTENT_SIZE;
    /// Where the quests section sits: after the referral section, before the floor's trailer.
    pub const QUESTS_AT: usize = Self::REFERRAL_AT + referral::SIZE;
    /// Where the markers of what the house has scheduled for this spin's stake sit, after the
    /// quests section: the link of its player to a referrer, then the credit of the stake's cut
    /// with the amount still pending beside it (`referral::CREDIT_SLOT`).
    pub const MARKERS_AT: usize = Self::QUESTS_AT + quests::SIZE;
    /// With the two sections, the markers and the floor's trailer after the generation: what
    /// every bet is placed at now, and what [`VERSION`] means. The trailer is the account's last
    /// bytes, and stays empty until the floor runs here. A spin of an earlier layout is brought
    /// to this one by its next bet.
    pub const OBSERVED_SIZE: usize = <Self as Referred>::CREDIT_MARK + referral::CREDIT_SLOT + observe::SIZE;
    /// From before quests: the referral section, then the trailer. Its referral section is read
    /// and written where it is until the next bet grows the spin.
    pub const REFERRED_SIZE: usize = Self::PERSISTENT_SIZE + referral::SIZE + observe::SIZE;

    // After the terms, so existing offsets are unchanged.
    pub fn generation(account: &AccountInfo) -> Result<u64, ProgramError> {
        let at = if Self::versioned(account) {
            Self::WITH_TERMS
        } else {
            match unversioned::generation_at(account.data_len()) {
                Some(at) => at,
                None => return Ok(0),
            }
        };
        let data = account.try_borrow()?;
        let bytes = data.get(at..at + 8).ok_or(ProgramError::InvalidAccountData)?;
        Ok(u64::from_le_bytes(bytes.try_into().unwrap()))
    }

    pub fn set_generation(account: &AccountInfo, generation: u64) -> ProgramResult {
        let mut data = account.try_borrow_mut_data()?;
        let bytes = data.get_mut(Self::WITH_TERMS..Self::PERSISTENT_SIZE).ok_or(ProgramError::InvalidAccountData)?;
        bytes.copy_from_slice(&generation.to_le_bytes());
        Ok(())
    }

    /// The version written on the account, whatever layout wrote it.
    pub fn version(account: &AccountInfo) -> Option<u64> {
        let data = account.try_borrow().ok()?;
        Some(u64::from_le_bytes(data.get(8..16)?.try_into().ok()?))
    }

    /// Whether the account says it is at today's layout.
    pub fn versioned(account: &AccountInfo) -> bool {
        Self::version(account) == Some(VERSION)
    }

    /// Writes today's version on an account just brought to today's layout.
    pub fn stamp(account: &AccountInfo) -> ProgramResult {
        account.try_borrow_mut_data()?.get_mut(8..16).ok_or(ProgramError::InvalidAccountData)?.copy_from_slice(&VERSION.to_le_bytes());
        Ok(())
    }

    fn has_referral(account: &AccountInfo) -> bool {
        Self::versioned(account) || unversioned::has_referral(account.data_len())
    }

    pub fn write_quests(account: &AccountInfo, section: &Quests) -> ProgramResult {
        if !Self::versioned(account) { return Err(ProgramError::InvalidAccountData); }
        section.write(&mut account.try_borrow_mut_data()?, Self::QUESTS_AT)
    }

    pub fn stops(&self) -> [u8; MAX_REELS] {
        let mut s = [0u8; MAX_REELS];
        s.copy_from_slice(&self.stops[..MAX_REELS]);
        s
    }

    pub fn set_stops(&mut self, s: &[u8; MAX_REELS]) {
        self.stops[..MAX_REELS].copy_from_slice(s);
    }

    /// Read-only, for the paths that must not write — `request_collect` reads a spin it is
    /// deliberately forbidden to mark, since requesting a payout is permissionless.
    pub fn load<'a>(account: &AccountInfo) -> Result<&'a Self, ProgramError> {
        let data = account.try_borrow()?;
        if data.len() < Self::SIZE { return Err(ProgramError::InvalidAccountData); }
        let s = bytemuck::try_from_bytes::<Self>(&data[..Self::SIZE])
            .map_err(|_| ProgramError::InvalidAccountData)
            .map(|r| unsafe { &*(r as *const Self) })?;
        if s.version != VERSION && s.version != unversioned::VERSION { return Err(ProgramError::InvalidAccountData); }
        Ok(s)
    }

    pub fn load_mut<'a>(account: &AccountInfo) -> Result<&'a mut Self, ProgramError> {
        let mut data = account.try_borrow_mut_data()?;
        if data.len() < Self::SIZE { return Err(ProgramError::InvalidAccountData); }
        let s = bytemuck::try_from_bytes_mut::<Self>(&mut data[..Self::SIZE])
            .map_err(|_| ProgramError::InvalidAccountData)
            .map(|r| unsafe { &mut *(r as *mut Self) })?;
        // 0 is a just-created account the settle callback is about to initialise. Every other
        // writer is gated on a status a zeroed spin cannot have. Reads use `load`, which is strict.
        if s.version != 0 && s.version != VERSION && s.version != unversioned::VERSION { return Err(ProgramError::InvalidAccountData); }
        Ok(s)
    }

    /// The terms this bet was placed under.
    pub fn terms<'a>(account: &AccountInfo) -> Result<&'a MachineConfig, ProgramError> {
        if account.data_len() < Self::WITH_TERMS {
            return Err(ProgramError::AccountDataTooSmall);
        }
        let data = account.try_borrow()?;
        bytemuck::try_from_bytes::<MachineConfig>(&data[Self::SIZE..Self::WITH_TERMS])
            .map_err(|_| ProgramError::InvalidAccountData)
            .map(|r| unsafe { &*(r as *const MachineConfig) })
    }

    pub fn write_terms(account: &AccountInfo, terms: &MachineConfig) -> ProgramResult {
        if account.data_len() < Self::WITH_TERMS {
            return Err(ProgramError::AccountDataTooSmall);
        }
        let mut data = account.try_borrow_mut_data()?;
        data[Self::SIZE..Self::WITH_TERMS].copy_from_slice(bytemuck::bytes_of(terms));
        Ok(())
    }
}

impl Play for Spin {
    type Game = Slots;
    const SEED: &'static [u8] = b"spin";

    /// The player, and the casino floor that plays on the player's behalf.
    fn members(human: &Pubkey) -> Vec<Pubkey> {
        casino_core::permission::ephemeral_members(&[*human, PRIVATE_CASINO])
    }

    fn owner(account: &AccountInfo) -> Result<[u8; 32], ProgramError> {
        Ok(Self::load(account)?.user)
    }
}

impl Quested for Spin {
    const NOT_PLAYED: u32 = GameError::NotPlayed as u32;

    fn quests(account: &AccountInfo) -> Option<Quests> {
        if !Self::versioned(account) && !unversioned::has_quests(account.data_len()) { return None; }
        Quests::read(&account.try_borrow().ok()?, Self::QUESTS_AT)
    }
}

impl Referred for Spin {
    /// The link of the spin's player to a referrer, then the credit of the stake's cut with the
    /// amount still pending beside it (`referral::CREDIT_SLOT`).
    const LINK_MARK: usize = Self::MARKERS_AT;
    const CREDIT_MARK: usize = Self::LINK_MARK + marker::SIZE;
    const LINK: u64 = crate::SlotsInstruction::LINK_REFERRAL;
    const CREDIT: u64 = crate::SlotsInstruction::CREDIT_REFERRAL;
    const PAY: u64 = crate::SlotsInstruction::PAY_REFERRAL;

    fn current(account: &AccountInfo) -> bool {
        account.owned_by(&crate::ID) && (Self::versioned(account) || unversioned::current(account.data_len()))
    }

    fn exists(account: &AccountInfo) -> bool {
        account.data_len() >= Self::SIZE && account.owned_by(&crate::ID)
    }

    fn referral(account: &AccountInfo) -> Option<Referral> {
        if !Self::has_referral(account) { return None; }
        Referral::read(&account.try_borrow().ok()?, Self::REFERRAL_AT)
    }

    fn write_referral(account: &AccountInfo, section: &Referral) -> ProgramResult {
        if !Self::has_referral(account) { return Err(ProgramError::InvalidAccountData); }
        section.write(&mut account.try_borrow_mut_data()?, Self::REFERRAL_AT)
    }

    fn counters<'a>(analytics: &AccountInfo) -> Option<&'a mut referral::Counters> {
        Analytics::referrals(analytics)
    }

    fn bring_up(
        account: &AccountInfo,
        house: &AccountInfo,
        analytics: &AccountInfo,
        ephemeral_vault: &AccountInfo,
        magic_program: &AccountInfo,
    ) -> Result<bool, ProgramError> {
        referrals::bring_up(account, house, analytics, ephemeral_vault, magic_program)
    }
}
