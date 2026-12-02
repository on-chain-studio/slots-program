//! Spins made before markers. All of it is here: once no spin from before is left, this file and
//! what names it go. The growing itself is the next bet's, which brings a spin of any other size
//! to the current one.

use casino_core::{observe, quests};

use crate::state::spin::Spin;

/// The size of a spin from before the markers: the two sections, then the trailer. Its sections
/// are read, and its referral section written, where they are until the next bet grows the spin.
pub const SPIN_SIZE: usize = Spin::QUESTS_AT + quests::SIZE + observe::SIZE;
