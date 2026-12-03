//! Spins made before markers. All of it is here: once no spin from before is left, this file and
//! what names it go. The growing itself is the next bet's, which brings a spin of any other size
//! to the current one.

use casino_core::play::Referred;
use casino_core::{marker, observe, quests};

use crate::state::spin::Spin;

/// The size of a spin from before the markers: the two sections, then the trailer. Its sections
/// are read, and its referral section written, where they are until the next bet grows the spin.
pub const SPIN_SIZE: usize = Spin::QUESTS_AT + quests::SIZE + observe::SIZE;

/// Devnet only: the size of a spin from the first marker build, before the credit's pending
/// amount. Read like [`SPIN_SIZE`]; mainnet never had one.
pub const DEVNET_SPIN_SIZE: usize = Spin::CREDIT_MARK + marker::SIZE + observe::SIZE;
