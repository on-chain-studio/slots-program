# slots-program — folder map

On-chain program for Slot Machines (crate `slots`, id `SLoTSdnm…`): a Pinocchio program written
with Solarium's `#[program]`, on top of `casino-core`. Also holds the game engine and the ops cli.

## Where things live
- `src/lib.rs` — the whole wire interface: every instruction, its number, accounts and args; the `include(...)` lists for casino-core's admin and play instructions.
- `src/instructions/` — one file per game instruction (`request_bet`, `resolve_bet`, `request_reveal`, `callback_reveal`, `hold`, `gamble`, `request_collect`, `resolve_collect`, `set_machine`, `close_spin`, `initialize`).
- `src/state/` — bytemuck accounts: `config.rs` (the shelf of machines), `spin.rs` (per player), `analytics.rs`.
- `src/constants.rs`, `src/error.rs` — fixed accounts and the `Casino` impl inputs; game error codes.
- `src/migrations/` — `unversioned.rs` (the only place a spin is told apart by its size: spins that still say version 1), `markers.rs`, `referrals.rs`. A spin's version decides its layout; a new layout raises `spin::VERSION` and adds no size.
- `src/utils/engine.rs` — bridge to the engine.
- `engine/` — `slots-engine`, its own crate: the rules, shared by the program and the wasm client. `engine/examples/solve.rs` writes `scripts/machines.json`.
- `cli/` — `slots-ops`, its own workspace (own lockfile), built on `casino-ops` and the client Solarium generates. `cli/src/play.rs` is the smoke play, `cli/src/machines.rs` the sheet.
- `tests/` — `layout.rs` (layout and wire pins), `program.rs` (the built `.so` in Mollusk, ignored by default).
- `scripts/machines.json` — the published sheet, written by the solver.
- `AUDIT.md` — the money audit. `README.md` — accounts, flow, operating.

## Entry points
- Program: the `#[program]` block in `src/lib.rs` (Solarium generates the dispatch).
- Build: `cargo build-sbf` → `target/deploy/slots.so`. Devnet builds add `--features devnet`, which turns on `write_account` (36), the raw write for making old-layout accounts; a mainnet build never has it, and there 36 refuses everything.
- Cli: `cd cli && cargo run -- <command>` (`setup`, `publish`, `verify`, `play [machine]`, `status`, `where`, `help`). Devnet unless `--mainnet`; TEE unless `--public`.
- Tests: `cargo test`; `cargo test --test program -- --ignored`; `(cd engine && cargo test --release)`.

## Invariants
- The `devnet` feature is never on for a mainnet build: `write_account` can write any account the program owns.
- Instruction numbers are append-only and never reused. 1–14 match the other games.
- 200k compute units is the hard limit. Never raise it.
- After `cargo build-sbf`, grep the output for `Stack offset`: it prints an error and still exits 0. Solarium inlines all instructions into one 4096-byte frame.
- `opt-level = "s"`, not `"z"`, in the program profile (see `Cargo.toml`).
- Direct lamport writes come after the last CPI. Never take a CPI program id from a caller account unpinned.
- `casino-core` is named without a rev on purpose; `Cargo.lock` holds the sha. Solarium is pinned by rev.
- `cli play` signs as the persistent test player (`casino_test_player.json`) with a session key, never as the admin.
- Keys live in `~/keys` (`$KEYS_DIR`), never in the repo.
- `main` is the development line; released builds are tags (`mainnet-<date>`).

## Never read
- `Cargo.lock`, `cli/Cargo.lock`, `engine/Cargo.lock`
- `target/`, `node_modules/` (untracked)
- `scripts/machines.json` (generated sheet; read only when the task is the sheet)
