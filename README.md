# OpenChip-8

A CHIP-8 emulator in Rust (cargo workspace: `chip8-core` library, `chip8-cli`
terminal/headless runner, and `chip8-asm` assembler library + CLI).
Headless verification and terminal play, no GUI, no external emulation crates.

## Build and run (fresh clone)

```sh
git clone <this repo> && cd OpenChip-8
cargo build
sh scripts/generate-goldens.sh   # regenerates git-ignored golden frames (roms/*.ppm)
sh verify.sh                     # fmt + clippy + build + test — must print "verify: OK"
```

Then, headless:

```sh
./target/debug/chip8-cli --frames 120 --screenshot /tmp/out.ppm roms/1-chip8-logo.ch8
./target/debug/chip8-cli --frames 200 --screenshot /tmp/game.ppm --input keys.txt roms/br8kout.ch8
```

Terminal play (SSH-friendly, ~60Hz, Esc exits):

```sh
./target/debug/chip8-cli --tui roms/br8kout.ch8
```

Keypad: `R`/`A` = left, `S`/`D` = right, `Esc` = quit.

## Release

Current version: `0.2.0` (tag `v0.2.0`).

`cargo build --release` produces `target/release/chip8-cli` and
`target/release/chip8-asm`. Check the version with:

```sh
./target/debug/chip8-cli --version
./target/debug/chip8-asm --version
```
CI builds debug + release from a fresh clone and runs `verify.sh` on push and pull request.

## Evidence

`sh scripts/evidence.sh` writes frame.ppm + evidence.txt to
`$(git rev-parse --git-dir)/openloop-evidence/` and ratchets `evidence.min`.
`sh scripts/check-milestones.sh` runs the full milestone checks.

See `CHANGELOG.md` for releases, `GOAL.md` for the goal, `PLAN.md` for increment history.
