//! Slot Machines. The `#[program]` block below is the whole wire interface: every instruction, its
//! number, its accounts in order and its arguments. What each one does lives in `instructions`.
//!
//! Everything below the game — the chain, the vault, MagicBlock, the VRF, the treasury
//! instructions — is `casino-core`, shared with the other cabinets on the shelf rather than
//! copied into this program. What is here is slots: the shelf of machines, the spin, and the
//! decisions a player makes between its rounds.

use solarium::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use solarium_program::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use solarium_program::{Account, Remaining, Signer};

// Public, so a client generated from the block below finds its argument types where it names them.
pub use casino_core::admin::*;
pub use casino_core::play::{ClaimReferral, CreditReferral, HasPlayed, LinkReferral, PayReferral, PlayedEnough, UpgradePermissions};
pub use crate::instructions::*;

pub mod constants;
pub mod migrations {
    pub mod markers;
    pub mod referrals;
    pub mod unversioned;
}
pub mod error;

pub mod instructions {
    pub mod initialize;
    pub mod set_machine;
    pub mod close_spin;

    pub mod request_bet;
    pub mod resolve_bet;
    pub mod request_reveal;
    pub mod callback_reveal;
    pub mod hold;
    pub mod gamble;
    pub mod request_collect;
    pub mod resolve_collect;
}

pub mod state;

pub mod utils {
    pub mod engine;
}

// Each discriminator is the little-endian u64 an instruction starts with, and they are the ones
// this program has always had: dense, append-only, never reused — renumbering would silently
// repoint old clients. 0 and 15 are answered by nothing (a retired slot and a reserved one), and
// the settle and VRF callbacks are called back by these numbers, so they can no more move than
// the rest.
//
// 1–14 are the same numbers, for the same instructions, as the other games on the shelf: they are
// all `casino-core`'s, and one set of operator tools (`casino-ops`) drives them all. Accounts are
// taken in the order listed; any past the last are ignored.
//
// `Signer` stands only where the handler's first check was that very signature, so a refusal
// still reads MissingRequiredSignature. The callbacks' authorities stay plain accounts: they are
// checked against a known key, and refused with the game's own error.
#[program(
    id = "SLoTSdnmBH5KtNJjhEYw1MeWTKAfRnFfQTTcpgwRn2Q",
    include(
        "casino-core/instructions/admin.rs",
        delegate = 2, undelegate = 3, request_undelegation = 4, open_ledger = 8,
        delegate_treasury = 9, undelegate_treasury = 10, close_ledger = 11, authorize_treasury = 12,
        set_privacy = 13, withdraw_house = 14, sync_analytics_permission = 35, write_account = 36,
    ),
    include(
        "casino-core/instructions/play.rs",
        upgrade_permissions = 24, has_played = 28, played_enough = 34, credit_referral = 29,
        link_referral = 33, claim_referral = 30, pay_referral = 31,
    ),
)]
impl Slots {
    /// Answered with nothing, whatever the accounts: the callback of a house withdrawal's
    /// receipt, which has nothing left to do once the vault has moved the value.
    #[instruction(discriminator = 0)]
    pub fn noop(&self) -> Result<()> {
        Ok(())
    }

    #[instruction(discriminator = 1)]
    pub fn initialize<'a>(
        &self,
        initializer: &Signer<'a>,
        config: &mut Account<'a>,
        house: &mut Account<'a>,
        analytics: &mut Account<'a>,
        permission: &mut Account<'a>,
        permission_program: &Account<'a>,
        system_program: &Account<'a>,
        args: initialize::Initialize,
    ) -> Result<()> {
        Ok(args.process(
            initializer.info.as_view(), config.info.as_view(), house.info.as_view(), analytics.info.as_view(), permission.info.as_view(),
            permission_program.info.as_view(), system_program.info.as_view(),
        )?)
    }




    #[instruction(discriminator = 5)]
    pub fn set_machine<'a>(
        &self,
        admin: &Signer<'a>,
        config: &mut Account<'a>,
        args: set_machine::SetMachine,
    ) -> Result<()> {
        Ok(args.process(admin.info.as_view(), config.info.as_view())?)
    }

    #[instruction(discriminator = 6)]
    pub fn grow_config<'a>(
        &self,
        admin: &Signer<'a>,
        config: &mut Account<'a>,
        system_program: &Account<'a>,
        args: GrowConfig,
    ) -> Result<()> {
        Ok(args.process::<Slots, state::config::MachineConfig, { state::config::VERSION }>(
            admin.info.as_view(), config.info.as_view(), system_program.info.as_view(),
        )?)
    }

    #[instruction(discriminator = 7)]
    pub fn close_spin<'a>(
        &self,
        admin: &Signer<'a>,
        house: &mut Account<'a>,
        spin: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        analytics: &mut Account<'a>,
        args: close_spin::CloseSpin,
    ) -> Result<()> {
        Ok(args.process(
            admin.info.as_view(), house.info.as_view(), spin.info.as_view(), ephemeral_vault.info.as_view(), magic_program.info.as_view(),
            analytics.info.as_view(),
        )?)
    }








    #[instruction(discriminator = 16)]
    pub fn request_bet<'a>(
        &self,
        wallet: &Signer<'a>,
        user: &Account<'a>,
        config: &Account<'a>,
        house: &mut Account<'a>,
        receipt: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        vault_program: &Account<'a>,
        house_ledger: &mut Account<'a>,
        magic_context: &mut Account<'a>,
        args: request_bet::RequestBet,
    ) -> Result<()> {
        Ok(args.process(
            wallet.info.as_view(), user.info.as_view(), config.info.as_view(), house.info.as_view(), receipt.info.as_view(), ephemeral_vault.info.as_view(),
            magic_program.info.as_view(), vault_program.info.as_view(), house_ledger.info.as_view(), magic_context.info.as_view(),
        )?)
    }

    /// The vault's settle callback for a stake.
    #[instruction(discriminator = 17)]
    pub fn resolve_bet<'a>(
        &self,
        receipt: &Account<'a>,
        vault_authority: &Account<'a>,
        config: &Account<'a>,
        house: &mut Account<'a>,
        spin: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        analytics: &mut Account<'a>,
        spin_permission: &mut Account<'a>,
        permission_program: &Account<'a>,
        rest: &Remaining<'a>,
        args: resolve_bet::ResolveBet,
    ) -> Result<()> {
        Ok(args.process(
            receipt.info.as_view(), vault_authority.info.as_view(), config.info.as_view(), house.info.as_view(), spin.info.as_view(),
            ephemeral_vault.info.as_view(), magic_program.info.as_view(), analytics.info.as_view(),
            spin_permission.info.as_view(), permission_program.info.as_view(),
            &rest.iter().map(|account| *account.as_view()).collect::<Vec<_>>(),
        )?)
    }

    #[instruction(discriminator = 18)]
    pub fn request_reveal<'a>(
        &self,
        user: &Account<'a>,
        house: &mut Account<'a>,
        spin: &mut Account<'a>,
        identity: &Account<'a>,
        oracle_queue: &mut Account<'a>,
        slot_hashes: &Account<'a>,
        system_program: &Account<'a>,
        vrf_program: &Account<'a>,
    ) -> Result<()> {
        Ok(request_reveal::RequestReveal.process(
            user.info.as_view(), house.info.as_view(), spin.info.as_view(), identity.info.as_view(), oracle_queue.info.as_view(), slot_hashes.info.as_view(),
            system_program.info.as_view(), vrf_program.info.as_view(),
        )?)
    }

    /// The VRF oracle's callback.
    #[instruction(discriminator = 19)]
    pub fn callback_reveal<'a>(
        &self,
        vrf_identity: &Signer<'a>,
        spin: &mut Account<'a>,
        args: callback_reveal::CallbackReveal,
    ) -> Result<()> {
        Ok(args.process(vrf_identity.info.as_view(), spin.info.as_view())?)
    }

    #[instruction(discriminator = 20)]
    pub fn hold<'a>(&self, signer: &Signer<'a>, spin: &mut Account<'a>, rest: &Remaining<'a>, args: hold::Hold) -> Result<()> {
        Ok(args.process(signer.info.as_view(), spin.info.as_view(), rest.iter().next().map(|store| store.as_view()))?)
    }

    #[instruction(discriminator = 21)]
    pub fn gamble<'a>(&self, signer: &Signer<'a>, spin: &mut Account<'a>, rest: &Remaining<'a>) -> Result<()> {
        Ok(gamble::Gamble.process(signer.info.as_view(), spin.info.as_view(), rest.iter().next().map(|store| store.as_view()))?)
    }

    #[instruction(discriminator = 22)]
    pub fn request_collect<'a>(
        &self,
        user: &Account<'a>,
        house: &mut Account<'a>,
        spin: &mut Account<'a>,
        receipt: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        vault_program: &Account<'a>,
        wallet: &Signer<'a>,
        house_ledger: &mut Account<'a>,
        magic_context: &mut Account<'a>,
        rest: &Remaining<'a>,
    ) -> Result<()> {
        Ok(request_collect::RequestCollect.process(
            user.info.as_view(), house.info.as_view(), spin.info.as_view(), receipt.info.as_view(), ephemeral_vault.info.as_view(),
            magic_program.info.as_view(), vault_program.info.as_view(), wallet.info.as_view(), house_ledger.info.as_view(),
            magic_context.info.as_view(), rest.iter().next().map(|store| store.as_view()),
        )?)
    }

    /// The vault's settle callback for a payout.
    #[instruction(discriminator = 23)]
    pub fn resolve_collect<'a>(
        &self,
        receipt: &Account<'a>,
        vault_authority: &Account<'a>,
        house: &mut Account<'a>,
        spin: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        analytics: &mut Account<'a>,
        args: resolve_collect::ResolveCollect,
    ) -> Result<()> {
        Ok(args.process(
            receipt.info.as_view(), vault_authority.info.as_view(), house.info.as_view(), spin.info.as_view(), ephemeral_vault.info.as_view(),
            magic_program.info.as_view(), analytics.info.as_view(),
        )?)
    }






    /// Room for the referral counters on `["analytics"]`, on basenet while it is undelegated.
    #[instruction(discriminator = 32)]
    pub fn grow_analytics<'a>(
        &self,
        admin: &Signer<'a>,
        analytics: &mut Account<'a>,
        system_program: &Account<'a>,
        args: GrowAnalytics,
    ) -> Result<()> {
        Ok(args.process::<Slots>(admin.info.as_view(), analytics.info.as_view(), system_program.info.as_view())?)
    }



}
