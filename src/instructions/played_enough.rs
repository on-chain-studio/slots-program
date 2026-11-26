use borsh::{BorshDeserialize, BorshSerialize};
use casino_core::chain::*;
use casino_core::{pda, quests};

use crate::constants::QUEST_VERIFIER;
use crate::error::GameError;
use crate::state::Spin;

/// Whether `wallet` has placed at least `times` bets, and on at least `days` days of the running
/// week (Monday to Sunday, UTC), for MagicBlock Quests. Counted from the spin's quests section,
/// which starts at nothing when the spin first has one. Asked and answered as `HasPlayed` is: by
/// the quest verifier key alone, by simulation, as success or `NotPlayed`.
/// Accounts: [verifier (signer), spin]
#[derive(BorshDeserialize, BorshSerialize)]
pub struct PlayedEnough {
    pub wallet: Pubkey,
    pub times:  u64,
    pub days:   u8,
}

impl PlayedEnough {
    #[inline(always)]
    pub fn process(&self, verifier: &AccountInfo, spin: &AccountInfo) -> ProgramResult {
        quests::require_verifier(verifier, &QUEST_VERIFIER)?;
        pda::validate(&crate::ID, spin, &[b"spin", self.wallet.as_ref()])?;
        let section = if spin.owned_by(&crate::ID) { Spin::quests(spin) } else { None };
        match section {
            Some(q) if q.played(self.times, self.days, unix_timestamp()?) => Ok(()),
            _ => Err(GameError::NotPlayed.into()),
        }
    }
}
