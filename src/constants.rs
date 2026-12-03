//! What this program says about itself. Everything else it calls — the vault, MagicBlock, the
//! VRF — is a property of the chain and lives in `casino_core::ids`, and so do the keys that
//! operate every game on the shelf.

use casino_core::chain::*;
use casino_core::ids::OPS_ONLY;
use casino_core::Casino;

use crate::Slots;

/// The casino floor program. It is top-level over spins, so it must be a member of their permission.
pub const PRIVATE_CASINO: Pubkey = Pubkey::from_str_const("EzQPZpLj8DccG7M7VCyr9kEm4wFLZi6pDGfxrAsLNz6z");

/// Just the house. There is no progressive jackpot here: with no pot to feed, the whole return
/// target lives in the machines themselves — 90% RTP, where scratch cards run 80% + 10% pot.
pub const TREASURIES: [&[u8]; 1] = [b"house"];

// The program's own fixed accounts, written out: an instruction compares the account it is handed
// with the constant instead of searching for the address.
// `the_fixed_accounts_agree_with_their_derivation` holds each to its seeds.

/// `["analytics"]`.
pub const ANALYTICS: Pubkey = Pubkey::from_str_const("68XX3KGW2DjKgXPt9kUzq8pvUAdMze4BZzs3QhrVL6aa");

/// `["house"]`, its bump, the seeds it signs with and its vault ledger.
pub const HOUSE: Pubkey = Pubkey::from_str_const("az8St98hmKSvcVYumsMWTNfTgy6mrnTXJxpzpN6UdMb");
pub const HOUSE_BUMP: u8 = 254;
pub const HOUSE_SEEDS: &[&[u8]] = &[b"house", &[HOUSE_BUMP]];
pub const HOUSE_LEDGER: Pubkey = Pubkey::from_str_const("GTKWfrZeQLCfx34pSR2fHSpvQCVVWxJkKASrtEXYhERf");

impl Casino for Slots {
    const ID: Pubkey = crate::ID;
    /// The ops key alone: it is also the upgrade authority and so is kept private anyway. The dev
    /// key is handled like a hot wallet — it must never move or reprice
    /// anything.
    const ADMINS: &'static [Pubkey] = &OPS_ONLY;
    const TREASURIES: &'static [&'static [u8]] = &TREASURIES;
    type Play = crate::state::spin::Spin;
    const HOUSE: Pubkey = HOUSE;
    const HOUSE_BUMP: u8 = HOUSE_BUMP;
    const HOUSE_SEEDS: &'static [&'static [u8]] = HOUSE_SEEDS;
    const HOUSE_LEDGER: Pubkey = HOUSE_LEDGER;
    const ANALYTICS: Pubkey = ANALYTICS;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixed_accounts_agree_with_their_derivation() {
        let find = |seed: &[u8]| Pubkey::find_program_address(&[seed], &crate::ID);
        assert_eq!(find(b"analytics").0, ANALYTICS);
        assert_eq!(find(b"house"), (HOUSE, HOUSE_BUMP));
        assert_eq!(casino_core::vault::ledger(&HOUSE), HOUSE_LEDGER);
    }
}
