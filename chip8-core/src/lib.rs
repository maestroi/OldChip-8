//! Minimal CHIP-8 emulator core (no external deps).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quirks {
    pub shift_reset_vf: bool,
    pub shift_v_x_only: bool,
    pub vf_reset_on_logic: bool,
    pub load_store_increment: bool,
    pub jump_with_offset: bool,
    pub wrap_clip: bool, // true = clip, false = wrap
}

impl Quirks {
    /// Timendus test-suite defaults (CHIP-8): every quirk off, wrap not clip.
    pub fn test_suite() -> Self {
        Quirks {
            shift_reset_vf: false,
            shift_v_x_only: false,
            vf_reset_on_logic: false,
            load_store_increment: false,
            jump_with_offset: false,
            wrap_clip: false,
        }
    }
}

impl Default for Quirks {
    fn default() -> Self {
        Quirks {
            shift_reset_vf: false,
            shift_v_x_only: false,
            vf_reset_on_logic: false,
            load_store_increment: false,
            jump_with_offset: false,
            wrap_clip: true,
        }
    }
}

pub const FONT_BASE: u16 = 0x50;
pub const FONT: [u8; 80] = [
    0xF0, 0x90, 0x90, 0x90, 0xF0, // 0
    0x20, 0x60, 0x20, 0x20, 0x70, // 1
    0xF0, 0x10, 0xF0, 0x80, 0xF0, // 2
    0xF0, 0x10, 0xF0, 0x10, 0xF0, // 3
    0x90, 0x90, 0xF0, 0x10, 0x10, // 4
    0xF0, 0x80, 0xF0, 0x10, 0xF0, // 5
    0xF0, 0x80, 0xF0, 0x90, 0xF0, // 6
    0xF0, 0x10, 0x20, 0x40, 0x40, // 7
    0xF0, 0x90, 0xF0, 0x90, 0xF0, // 8
    0xF0, 0x90, 0xF0, 0x10, 0xF0, // 9
    0xF0, 0x90, 0xF0, 0x90, 0x90, // A
    0xE0, 0x90, 0xE0, 0x90, 0xE0, // B
    0xF0, 0x80, 0x80, 0x80, 0xF0, // C
    0xE0, 0x90, 0x90, 0x90, 0xE0, // D
    0xF0, 0x80, 0xF0, 0x80, 0xF0, // E
    0xF0, 0x80, 0xF0, 0x80, 0x80, // F
];

#[derive(Clone, Debug)]
pub struct Cpu {
    pub memory: [u8; 4096],
    pub v: [u8; 16],
    pub i: u16,
    pub pc: u16,
    pub stack: [u16; 16],
    pub sp: usize,
    pub delay: u8,
    pub sound: u8,
    pub screen: [bool; 64 * 32],
    pub keys: [bool; 16],
    pub quirks: Quirks,
    pub halted: bool,
}

impl Cpu {
    pub fn new() -> Self {
        let mut memory = [0u8; 4096];
        memory[FONT_BASE as usize..FONT_BASE as usize + FONT.len()].copy_from_slice(&FONT);
        Cpu {
            memory,
            v: [0u8; 16],
            i: 0,
            pc: 0x200,
            stack: [0u16; 16],
            sp: 0,
            delay: 0,
            sound: 0,
            screen: [false; 64 * 32],
            keys: [false; 16],
            quirks: Quirks::default(),
            halted: false,
        }
    }

    pub fn load_rom(&mut self, rom: &[u8]) {
        assert!(rom.len() <= 4096 - 0x200);
        self.memory[0x200..0x200 + rom.len()].copy_from_slice(rom);
    }

    fn fetch(&self) -> u16 {
        let p = self.pc as usize;
        (self.memory[p] as u16) << 8 | self.memory[p + 1] as u16
    }

    pub fn step(&mut self) {
        let op = self.fetch();
        self.pc = self.pc.wrapping_add(2);
        let x = ((op >> 8) & 0xF) as usize;
        let y = ((op >> 4) & 0xF) as usize;
        let n = (op & 0xF) as u8;
        let nn = (op & 0xFF) as u8;
        let nnn = op & 0xFFF;
        let _ = n;
        match op & 0xF000 {
            0x0000 => match op & 0x00FF {
                0x0000 => self.halted = true,
                0x00E0 => self.screen = [false; 64 * 32],
                0x00EE => {
                    self.sp = self.sp.saturating_sub(1);
                    self.pc = self.stack[self.sp];
                }
                _ => unimplemented!("opcode not yet implemented"),
            },
            0x1000 => self.pc = nnn,
            0x2000 => {
                self.stack[self.sp] = self.pc;
                self.sp += 1;
                self.pc = nnn;
            }
            0x3000 => {
                if self.v[x] == nn {
                    self.pc = self.pc.wrapping_add(2);
                }
            }
            0x4000 => {
                if self.v[x] != nn {
                    self.pc = self.pc.wrapping_add(2);
                }
            }
            0x5000 => {
                if self.v[x] == self.v[y] {
                    self.pc = self.pc.wrapping_add(2);
                }
            }
            0x6000 => self.v[x] = nn,
            0x7000 => self.v[x] = self.v[x].wrapping_add(nn),
            0x8000 => match op & 0x0F {
                0x0 => self.v[x] = self.v[y],
                0x1 => {
                    self.v[x] |= self.v[y];
                    if self.quirks.vf_reset_on_logic {
                        self.v[0xF] = 0;
                    }
                }
                0x2 => {
                    self.v[x] &= self.v[y];
                    if self.quirks.vf_reset_on_logic {
                        self.v[0xF] = 0;
                    }
                }
                0x3 => {
                    self.v[x] ^= self.v[y];
                    if self.quirks.vf_reset_on_logic {
                        self.v[0xF] = 0;
                    }
                }
                0x4 => {
                    let r = self.v[x] as u16 + self.v[y] as u16;
                    self.v[0xF] = if r > 0xFF { 1 } else { 0 };
                    self.v[x] = r as u8;
                }
                0x5 => {
                    let r = self.v[x] as i16 - self.v[y] as i16;
                    self.v[0xF] = if self.v[x] >= self.v[y] { 1 } else { 0 };
                    self.v[x] = r as u8;
                }
                0x6 => {
                    if self.quirks.shift_v_x_only {
                        let b = self.v[x] & 1;
                        self.v[x] >>= 1;
                        self.v[0xF] = b;
                    } else {
                        let b = self.v[y] & 1;
                        self.v[x] = self.v[y] >> 1;
                        self.v[0xF] = b;
                    }
                    if self.quirks.shift_reset_vf {
                        self.v[0xF] = 0;
                    }
                }
                0x7 => {
                    let r = self.v[y] as i16 - self.v[x] as i16;
                    self.v[0xF] = if self.v[y] >= self.v[x] { 1 } else { 0 };
                    self.v[x] = r as u8;
                }
                0xE => {
                    if self.quirks.shift_v_x_only {
                        let b = (self.v[x] >> 7) & 1;
                        self.v[x] <<= 1;
                        self.v[0xF] = b;
                    } else {
                        let b = (self.v[y] >> 7) & 1;
                        self.v[x] = self.v[y] << 1;
                        self.v[0xF] = b;
                    }
                    if self.quirks.shift_reset_vf {
                        self.v[0xF] = 0;
                    }
                }
                _ => unimplemented!("opcode not yet implemented"),
            },
            0x9000 => {
                if self.v[x] != self.v[y] {
                    self.pc = self.pc.wrapping_add(2);
                }
            }
            0xA000 => {
                self.i = nnn;
            }
            0xB000 => {
                if self.quirks.jump_with_offset {
                    self.pc = self.pc.wrapping_add(nnn);
                } else {
                    self.pc = self.v[0] as u16 + nnn;
                }
            }
            0xC000 => {
                self.v[x] = nn & rand8();
            }
            0xD000 => self.draw(x, y, n),
            0xE000 => match op & 0x00FF {
                0x009E => {
                    if self.keys[self.v[x] as usize % 16] {
                        self.pc = self.pc.wrapping_add(2);
                    }
                }
                0x00A1 => {
                    if !self.keys[self.v[x] as usize % 16] {
                        self.pc = self.pc.wrapping_add(2);
                    }
                }
                _ => unimplemented!("opcode not yet implemented"),
            },
            0xF000 => match op & 0x00FF {
                0x0007 => self.v[x] = self.delay,
                0x000A => {
                    // wait for key press (non-blocking headless: pick key 0 if any, else 0)
                    let pressed = self.keys.iter().position(|&k| k);
                    self.v[x] = pressed.unwrap_or(0) as u8;
                }
                0x001A => {
                    // wait for key release (non-blocking headless: no-op)
                }
                0x0029 => {
                    self.i = FONT_BASE + u16::from(self.v[x] & 0x0F) * 5;
                }
                0x0033 => {
                    let val = self.v[x];
                    let i = self.i as usize;
                    self.memory[i] = val / 100;
                    self.memory[i + 1] = (val / 10) % 10;
                    self.memory[i + 2] = val % 10;
                }
                0x0015 => self.delay = self.v[x],
                0x0018 => self.sound = self.v[x],
                0x001E => self.delay = self.delay.wrapping_add(self.v[x]),
                0x001F => self.sound = self.sound.wrapping_add(self.v[x]),
                0x0055 => {
                    self.memory[self.i as usize] = self.v[x];
                    if self.quirks.load_store_increment {
                        self.i = self.i.wrapping_add(1);
                    }
                }
                0x0065 => {
                    self.v[x] = self.memory[self.i as usize];
                    if self.quirks.load_store_increment {
                        self.i = self.i.wrapping_add(1);
                    }
                }
                _ => unimplemented!("opcode not yet implemented"),
            },
            _ => unimplemented!("opcode not yet implemented"),
        }
    }

    fn draw(&mut self, x: usize, y: usize, n: u8) {
        let vx = self.v[x] as usize;
        let vy = self.v[y] as usize;
        let mut vf_xor = false;
        for row in 0..n as usize {
            let sprite = self.memory[(self.i as usize + row) % 4096];
            for col in 0..8 {
                if sprite & (0x80 >> col) != 0 {
                    let sx = vx.wrapping_add(col);
                    let sy = vy.wrapping_add(row);
                    let (sx, sy) = if self.quirks.wrap_clip {
                        if sx >= 64 || sy >= 32 {
                            continue;
                        }
                        (sx, sy)
                    } else {
                        (sx % 64, sy % 32)
                    };
                    let idx = sy * 64 + sx;
                    if self.screen[idx] {
                        vf_xor = true;
                    }
                    self.screen[idx] = !self.screen[idx];
                }
            }
        }
        self.v[0xF] = if vf_xor { 1 } else { 0 };
    }

    pub fn tick_timers(&mut self) {
        if self.delay > 0 {
            self.delay -= 1;
        }
        if self.sound > 0 {
            self.sound -= 1;
        }
    }

    pub fn run_frame(&mut self, instructions: usize) {
        for _ in 0..instructions {
            if self.halted {
                return;
            }
            self.step();
        }
        self.tick_timers();
    }

    /// Render the 64x32 screen as 64x16 unicode half-block cells (std-only).
    /// Top pixel -> ▀/█, bottom -> ▄/█; both off -> blank cell.
    /// TUI key-drain: hold-on-press; a direction key releases the opposite one. Returns true if the byte is Esc.
    /// Standard layout: 1-4 -> 0-3, Q-W-E-R -> 4-7, A-S-D-F -> 8-11, Z-X-C-V -> 12-15; Esc -> true.
    pub fn handle_tui_byte(&mut self, b: u8) -> bool {
        if b == 0x1b {
            return true;
        }
        let up = b.to_ascii_uppercase();
        let key = match up {
            b'1' => 0,
            b'2' => 1,
            b'3' => 2,
            b'4' => 3,
            b'Q' => 4,
            b'W' => 5,
            b'E' => 6,
            b'R' => 7,
            b'A' => 8,
            b'S' => 9,
            b'D' => 10,
            b'F' => 11,
            b'Z' => 12,
            b'X' => 13,
            b'C' => 14,
            b'V' => 15,
            _ => return false,
        };
        self.keys[key] = true;
        if key == 7 {
            self.keys[9] = false;
        } else if key == 9 {
            self.keys[7] = false;
        }
        false
    }

    pub fn render_half_blocks(&self) -> String {
        let mut out = String::new();
        for row in 0..16 {
            for col in 0..64 {
                let top = self.screen[(row * 2) * 64 + col];
                let bottom = self.screen[(row * 2 + 1) * 64 + col];
                let c = match (top, bottom) {
                    (true, true) => '\u{2588}',
                    (true, false) => '\u{2580}',
                    (false, true) => '\u{2584}',
                    (false, false) => ' ',
                };
                out.push(c);
            }
            out.push('\n');
        }
        out
    }

    pub fn non_blank(&self) -> bool {
        self.screen.iter().any(|&p| p)
    }
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

fn rand8() -> u8 {
    // deterministic-ish LCG seeded once per process; fine for headless runs
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEED: AtomicU32 = AtomicU32::new(0x12345678);
    let s = SEED
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
            Some(v.wrapping_mul(1664525).wrapping_add(1013904223))
        })
        .unwrap_or(0x12345678);
    (s >> 24) as u8
}
