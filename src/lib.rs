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
pub use crate::instructions::*;

pub mod constants;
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
    pub mod upgrade_permissions;
    pub mod has_played;
    pub mod played_enough;
    pub mod credit_referral;
    pub mod link_referral;
    pub mod claim_referral;
    pub mod pay_referral;
    pub mod schedule_collect;
    pub mod pay_collect;
}

pub mod state;

pub mod utils {
    pub mod accounts;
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
#[program(id = "SLoTSdnmBH5KtNJjhEYw1MeWTKAfRnFfQTTcpgwRn2Q")]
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

    #[instruction(discriminator = 2)]
    pub fn delegate<'a>(
        &self,
        payer: &Signer<'a>,
        pda: &mut Account<'a>,
        owner_program: &Account<'a>,
        buffer: &mut Account<'a>,
        delegation_record: &mut Account<'a>,
        delegation_metadata: &mut Account<'a>,
        delegation_program: &Account<'a>,
        system_program: &Account<'a>,
        args: delegation::Delegate,
    ) -> Result<()> {
        Ok(args.process::<Slots>(
            payer.info.as_view(), pda.info.as_view(), owner_program.info.as_view(), buffer.info.as_view(), delegation_record.info.as_view(),
            delegation_metadata.info.as_view(), delegation_program.info.as_view(), system_program.info.as_view(),
        )?)
    }

    /// Called by the delegation program with its own fixed tag; 3 is kept as it always was.
    #[instruction(discriminator = 3, alias = "global:process_undelegation")]
    pub fn undelegate<'a>(
        &self,
        delegated_pda: &mut Account<'a>,
        buffer: &mut Account<'a>,
        payer: &mut Account<'a>,
        system_program: &Account<'a>,
        args: delegation::Undelegate,
    ) -> Result<()> {
        Ok(args.process::<Slots>(delegated_pda.info.as_view(), buffer.info.as_view(), payer.info.as_view(), system_program.info.as_view())?)
    }

    #[instruction(discriminator = 4)]
    pub fn request_undelegation<'a>(
        &self,
        payer: &Signer<'a>,
        pda: &mut Account<'a>,
        magic_context: &mut Account<'a>,
        magic_program: &Account<'a>,
        fees_vault: &mut Account<'a>,
    ) -> Result<()> {
        Ok(delegation::RequestUndelegation.process::<Slots>(
            payer.info.as_view(), pda.info.as_view(), magic_context.info.as_view(), magic_program.info.as_view(), fees_vault.info.as_view(),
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

    #[instruction(discriminator = 8)]
    pub fn open_ledger<'a>(
        &self,
        admin: &Signer<'a>,
        treasury: &mut Account<'a>,
        ledger: &mut Account<'a>,
        permission: &mut Account<'a>,
        permission_program: &Account<'a>,
        vault_program: &Account<'a>,
        system_program: &Account<'a>,
        args: open_ledger::OpenLedger,
    ) -> Result<()> {
        Ok(args.process::<Slots>(
            admin.info.as_view(), treasury.info.as_view(), ledger.info.as_view(), permission.info.as_view(), permission_program.info.as_view(),
            vault_program.info.as_view(), system_program.info.as_view(),
        )?)
    }

    #[instruction(discriminator = 9)]
    pub fn delegate_treasury<'a>(
        &self,
        admin: &Signer<'a>,
        treasury: &mut Account<'a>,
        buffer: &mut Account<'a>,
        delegation_record: &mut Account<'a>,
        delegation_metadata: &mut Account<'a>,
        ledger: &mut Account<'a>,
        vault_program: &Account<'a>,
        delegation_program: &Account<'a>,
        system_program: &Account<'a>,
        args: delegate_treasury::DelegateTreasury,
    ) -> Result<()> {
        Ok(args.process::<Slots>(
            admin.info.as_view(), treasury.info.as_view(), buffer.info.as_view(), delegation_record.info.as_view(),
            delegation_metadata.info.as_view(), ledger.info.as_view(), vault_program.info.as_view(), delegation_program.info.as_view(),
            system_program.info.as_view(),
        )?)
    }

    #[instruction(discriminator = 10)]
    pub fn undelegate_treasury<'a>(
        &self,
        admin: &Signer<'a>,
        treasury: &mut Account<'a>,
        ledger: &mut Account<'a>,
        vault_program: &Account<'a>,
        magic_program: &Account<'a>,
        magic_context: &mut Account<'a>,
        fees_vault: &mut Account<'a>,
        args: undelegate_treasury::UndelegateTreasury,
    ) -> Result<()> {
        Ok(args.process::<Slots>(
            admin.info.as_view(), treasury.info.as_view(), ledger.info.as_view(), vault_program.info.as_view(), magic_program.info.as_view(),
            magic_context.info.as_view(), fees_vault.info.as_view(),
        )?)
    }

    /// Takes a (reserve token, treasury token) pair per non-zero mint after the named accounts.
    #[instruction(discriminator = 11)]
    pub fn close_ledger<'a>(
        &self,
        admin: &Signer<'a>,
        treasury: &mut Account<'a>,
        ledger: &mut Account<'a>,
        reserve: &mut Account<'a>,
        permission: &mut Account<'a>,
        permission_program: &Account<'a>,
        vault_program: &Account<'a>,
        token_program: &Account<'a>,
        system_program: &Account<'a>,
        token_accounts: &Remaining<'a>,
        args: close_ledger::CloseLedger,
    ) -> Result<()> {
        Ok(args.process::<Slots>(
            admin.info.as_view(), treasury.info.as_view(), ledger.info.as_view(), reserve.info.as_view(), permission.info.as_view(),
            permission_program.info.as_view(), vault_program.info.as_view(), token_program.info.as_view(), system_program.info.as_view(),
            &token_accounts.iter().map(|account| *account.as_view()).collect::<Vec<_>>(),
        )?)
    }

    #[instruction(discriminator = 12)]
    pub fn authorize_treasury<'a>(
        &self,
        admin: &Signer<'a>,
        treasury: &mut Account<'a>,
        ledger: &mut Account<'a>,
        vault_program: &Account<'a>,
        args: authorize_treasury::AuthorizeTreasury,
    ) -> Result<()> {
        Ok(args.process::<Slots>(admin.info.as_view(), treasury.info.as_view(), ledger.info.as_view(), vault_program.info.as_view())?)
    }

    #[instruction(discriminator = 13)]
    pub fn set_privacy<'a>(
        &self,
        admin: &Signer<'a>,
        treasury: &mut Account<'a>,
        ledger: &mut Account<'a>,
        permission: &mut Account<'a>,
        permission_program: &Account<'a>,
        vault_program: &Account<'a>,
        system_program: &Account<'a>,
        args: set_privacy::SetPrivacy,
    ) -> Result<()> {
        Ok(args.process::<Slots>(
            admin.info.as_view(), treasury.info.as_view(), ledger.info.as_view(), permission.info.as_view(), permission_program.info.as_view(),
            vault_program.info.as_view(), system_program.info.as_view(),
        )?)
    }

    #[instruction(discriminator = 14)]
    #[allow(clippy::too_many_arguments)]
    pub fn withdraw_house<'a>(
        &self,
        admin: &Signer<'a>,
        house: &mut Account<'a>,
        house_ledger: &mut Account<'a>,
        receipt: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        vault_program: &Account<'a>,
        magic_context: &mut Account<'a>,
        args: withdraw_house::WithdrawHouse,
    ) -> Result<()> {
        Ok(args.process::<Slots>(
            admin.info.as_view(), house.info.as_view(), house_ledger.info.as_view(), receipt.info.as_view(),
            ephemeral_vault.info.as_view(), magic_program.info.as_view(), vault_program.info.as_view(), magic_context.info.as_view(),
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
    pub fn hold<'a>(&self, signer: &Signer<'a>, spin: &mut Account<'a>, args: hold::Hold) -> Result<()> {
        Ok(args.process(signer.info.as_view(), spin.info.as_view())?)
    }

    #[instruction(discriminator = 21)]
    pub fn gamble<'a>(&self, signer: &Signer<'a>, spin: &mut Account<'a>) -> Result<()> {
        Ok(gamble::Gamble.process(signer.info.as_view(), spin.info.as_view())?)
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
    ) -> Result<()> {
        Ok(request_collect::RequestCollect.process(
            user.info.as_view(), house.info.as_view(), spin.info.as_view(), receipt.info.as_view(), ephemeral_vault.info.as_view(),
            magic_program.info.as_view(), vault_program.info.as_view(), wallet.info.as_view(), house_ledger.info.as_view(),
            magic_context.info.as_view(),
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

    #[instruction(discriminator = 24)]
    pub fn upgrade_permissions<'a>(
        &self,
        user: &Account<'a>,
        spin: &Account<'a>,
        permission: &mut Account<'a>,
        house: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        permission_program: &Account<'a>,
    ) -> Result<()> {
        Ok(upgrade_permissions::UpgradePermissions.process(
            user.info.as_view(), spin.info.as_view(), permission.info.as_view(), house.info.as_view(),
            ephemeral_vault.info.as_view(), magic_program.info.as_view(), permission_program.info.as_view(),
        )?)
    }

    /// The house paying a spin it was asked to collect: the fire of the spin's payout crank, and
    /// nothing else's.
    #[instruction(discriminator = 26)]
    pub fn pay_collect<'a>(
        &self,
        house: &mut Account<'a>,
        house_ledger: &mut Account<'a>,
        spin: &mut Account<'a>,
        player_ledger: &mut Account<'a>,
        vault_program: &Account<'a>,
        analytics: &mut Account<'a>,
        instructions: &Account<'a>,
        crank: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        args: pay_collect::PayCollect,
    ) -> Result<()> {
        let fire = casino_core::crank::Fire {
            instructions: instructions.info.as_view(), crank: crank.info.as_view(),
            vault: ephemeral_vault.info.as_view(), magic_program: magic_program.info.as_view(),
        };
        Ok(args.process(
            house.info.as_view(), house_ledger.info.as_view(), spin.info.as_view(), player_ledger.info.as_view(),
            vault_program.info.as_view(), analytics.info.as_view(), &fire,
        )?)
    }

    /// Names no ledger: the player, their session key or — once nothing is left to decide —
    /// anyone asks; the house's own crank pays (`PayCollect`).
    #[instruction(discriminator = 27)]
    pub fn schedule_collect<'a>(
        &self,
        collector: &Signer<'a>,
        user: &Account<'a>,
        house: &mut Account<'a>,
        spin: &Account<'a>,
        crank: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        _hydra: &Account<'a>,
    ) -> Result<()> {
        Ok(schedule_collect::ScheduleCollect.process(
            collector.info.as_view(), user.info.as_view(), house.info.as_view(), spin.info.as_view(),
            crank.info.as_view(), ephemeral_vault.info.as_view(), magic_program.info.as_view(),
        )?)
    }

    /// MagicBlock Quests' lookup: has this wallet ever spun? Simulated on the TEE by the quest
    /// verifier key only; success means yes, `NotPlayed` no.
    #[instruction(discriminator = 28)]
    pub fn has_played<'a>(&self, verifier: &Signer<'a>, spin: &Account<'a>, args: has_played::HasPlayed) -> Result<()> {
        Ok(args.process(verifier.info.as_view(), spin.info.as_view())?)
    }

    /// The house crediting a referrer their cut of a referred stake: a step of the player's
    /// referral crank, and nothing else's.
    #[instruction(discriminator = 29)]
    pub fn credit_referral<'a>(
        &self,
        house: &mut Account<'a>,
        spin: &mut Account<'a>,
        analytics: &mut Account<'a>,
        player: &mut Account<'a>,
        instructions: &Account<'a>,
        crank: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        args: credit_referral::CreditReferral,
    ) -> Result<()> {
        let fire = casino_core::crank::Fire {
            instructions: instructions.info.as_view(), crank: crank.info.as_view(),
            vault: ephemeral_vault.info.as_view(), magic_program: magic_program.info.as_view(),
        };
        Ok(args.process(house.info.as_view(), spin.info.as_view(), analytics.info.as_view(), player.info.as_view(), &fire)?)
    }

    /// Names no ledger: anyone asks, and the house's own crank pays the referrer (`PayReferral`).
    #[instruction(discriminator = 30)]
    pub fn claim_referral<'a>(
        &self,
        claimer: &Signer<'a>,
        user: &Account<'a>,
        house: &mut Account<'a>,
        spin: &Account<'a>,
        crank: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        _hydra: &Account<'a>,
    ) -> Result<()> {
        Ok(claim_referral::ClaimReferral.process(
            claimer.info.as_view(), user.info.as_view(), house.info.as_view(), spin.info.as_view(),
            crank.info.as_view(), ephemeral_vault.info.as_view(), magic_program.info.as_view(),
        )?)
    }

    /// The house paying a referrer what they are owed: a step of the spin's referral payout
    /// crank, and nothing else's. `rest` is the look's accounts or the payment's, then the fire's.
    #[instruction(discriminator = 31)]
    pub fn pay_referral<'a>(&self, house: &mut Account<'a>, rest: &Remaining<'a>, args: pay_referral::PayReferral) -> Result<()> {
        Ok(args.process(house.info.as_view(), &rest.iter().map(|account| *account.as_view()).collect::<Vec<_>>())?)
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

    /// The house finding the referrer behind a referral code: the first step of the player's
    /// referral crank, and nothing else's.
    #[instruction(discriminator = 33)]
    pub fn link_referral<'a>(
        &self,
        house: &mut Account<'a>,
        code: &Account<'a>,
        spin: &Account<'a>,
        instructions: &Account<'a>,
        crank: &mut Account<'a>,
        ephemeral_vault: &mut Account<'a>,
        magic_program: &Account<'a>,
        args: link_referral::LinkReferral,
    ) -> Result<()> {
        let fire = casino_core::crank::Fire {
            instructions: instructions.info.as_view(), crank: crank.info.as_view(),
            vault: ephemeral_vault.info.as_view(), magic_program: magic_program.info.as_view(),
        };
        Ok(args.process(house.info.as_view(), code.info.as_view(), spin.info.as_view(), &fire)?)
    }

    /// MagicBlock Quests' lookup: has this wallet placed at least so many bets, on at least so
    /// many days of this week? Asked and answered as `has_played` is.
    #[instruction(discriminator = 34)]
    pub fn played_enough<'a>(&self, verifier: &Signer<'a>, spin: &Account<'a>, args: played_enough::PlayedEnough) -> Result<()> {
        Ok(args.process(verifier.info.as_view(), spin.info.as_view())?)
    }
}
