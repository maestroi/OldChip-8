# Changelog

## 0.2.0 — 2026-12-20

Bug fixes and assembler release.

- Renamed the project to OpenChip-8.
- `chip8-core`: initialize the standard 5x7 font table at `0x050` on CPU creation/reset.
- `chip8-core`: fix `FX29` (`LD F, Vx`) to set `I` to `FONT_BASE + (Vx & 0x0F) * 5`.
- `chip8-core`: fix `FX33` (`LD B, Vx`) to store BCD digits of `Vx` at `I`.
- `chip8-asm`: standalone CHIP-8 assembler library and CLI.
- `chip8-cli`: add `--version`/`-V` and `--help`/`-h`.
- Regression tests covering all 16 font digits, framebuffer rendering, debugger I register, snapshots and reset.

## 0.1.0 — 2026-12-10

First working release.

- `chip8-core`: CHIP-8 CPU (full opcode table, quirks config, timers, draw, half-block render, TUI key handling).
- `chip8-cli`: headless `--frames N --screenshot out.ppm` (exit 0, P6 64x32), `--quirks test-suite`, `--input keys.txt`, `--tui` (~60Hz, Esc exit).
- Test ROMs 1–7 pass (golden hashes), game `br8kout` title + scripted gameplay goldens, `danm8ku` golden.
- `scripts/evidence.sh` ratchet (git-dir/openloop-evidence/), `scripts/check-milestones.sh`, pty harnesses.
- CI: `.github/workflows/ci.yml` — fresh clone build, release binaries, `verify.sh` on push and pull_request.
