//! Spins from before the version on the account told its layout: every one of them says version 1,
//! whichever layout wrote it, so here — and only here — a spin is told apart by its size. A spin
//! that says [`crate::state::spin::VERSION`] never comes here. No size is ever added: a new
//! layout raises the version. Once no spin says 1, this file and what names it go.

use crate::migrations::markers;
use crate::state::spin::Spin;

/// What every spin said before layouts were numbered.
pub const VERSION: u64 = 1;

/// The sizes before machines carried run rules (344-byte terms). A spin left at one of them is
/// closed and re-created on its next bet, which needs its generation.
const LEGACY_WITH_TERMS: usize = Spin::SIZE + 344;
const LEGACY_PERSISTENT_SIZE: usize = LEGACY_WITH_TERMS + 8;

/// Where a spin of this size keeps its generation; none, for one from before it had any.
pub fn generation_at(len: usize) -> Option<usize> {
    match len {
        Spin::WITH_TERMS | LEGACY_WITH_TERMS => None,
        LEGACY_PERSISTENT_SIZE => Some(LEGACY_WITH_TERMS),
        _ => Some(Spin::WITH_TERMS),
    }
}

/// Whether a spin of this size is laid out as today's, short only of the version saying so.
pub fn current(len: usize) -> bool {
    len == Spin::OBSERVED_SIZE
}

pub fn has_referral(len: usize) -> bool {
    matches!(len, Spin::OBSERVED_SIZE | markers::SPIN_SIZE | markers::DEVNET_SPIN_SIZE | Spin::REFERRED_SIZE)
}

pub fn has_quests(len: usize) -> bool {
    matches!(len, Spin::OBSERVED_SIZE | markers::SPIN_SIZE | markers::DEVNET_SPIN_SIZE)
}
