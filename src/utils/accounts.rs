//! The checks an instruction makes on the fixed accounts it is handed before it reads them.

use casino_core::chain::*;
use casino_core::CoreError;

/// Refuses unless `account` is the one at `key`.
pub fn require(account: &AccountInfo, key: &Pubkey) -> ProgramResult {
    if account.address() != key {
        return Err(CoreError::InvalidPDA.into());
    }
    Ok(())
}
