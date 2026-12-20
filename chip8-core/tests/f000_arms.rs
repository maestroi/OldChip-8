use chip8_core::{Cpu, FONT, FONT_BASE};

fn cpu_with_op(op: u16) -> Cpu {
    let mut cpu = Cpu::new();
    cpu.memory[0x200] = (op >> 8) as u8;
    cpu.memory[0x201] = op as u8;
    cpu.pc = 0x200;
    cpu
}

#[test]
fn font_is_initialized_on_new_cpu() {
    let cpu = Cpu::new();
    let base = FONT_BASE as usize;
    assert_eq!(&cpu.memory[base..base + FONT.len()], &FONT);
}

#[test]
fn fx29_points_i_at_each_font_digit() {
    for digit in 0..16u8 {
        let mut cpu = cpu_with_op(0xF029);
        cpu.i = 0x300;
        cpu.v[0] = digit;
        cpu.step();
        let expected = FONT_BASE + u16::from(digit) * 5;
        assert_eq!(cpu.i, expected, "digit {digit:x}");
        let idx = (digit * 5) as usize;
        let base = expected as usize;
        assert_eq!(
            &cpu.memory[base..base + 5],
            &FONT[idx..idx + 5],
            "digit {digit:x}"
        );
    }
}

#[test]
fn fx29_masks_to_low_nibble() {
    let mut cpu = cpu_with_op(0xF029);
    cpu.v[0] = 0xF5;
    cpu.step();
    assert_eq!(cpu.i, FONT_BASE + 5 * 5);
}

#[test]
fn fx29_draws_digit_five_framebuffer() {
    let mut cpu = Cpu::new();
    let rom = [
        0x60, 0x05, // LD V0, 5
        0xA3, 0x00, // LD I, 0x300
        0x61, 0x10, // LD V1, 0x10
        0x62, 0x08, // LD V2, 0x08
        0xF0, 0x29, // LD F, V0
        0xD1, 0x25, // DRW V1, V2, 5
    ];
    cpu.memory[0x200..0x200 + rom.len()].copy_from_slice(&rom);
    cpu.pc = 0x200;
    for _ in 0..rom.len() / 2 {
        cpu.step();
    }
    assert_eq!(cpu.i, FONT_BASE + 5 * 5);
    let glyph = [0xF0, 0x80, 0xF0, 0x10, 0xF0];
    for (row, &byte) in glyph.iter().enumerate() {
        for col in 0..8 {
            let expected = byte & (0x80 >> col) != 0;
            assert_eq!(
                cpu.screen[(8 + row) * 64 + (16 + col)],
                expected,
                "pixel ({}, {})",
                16 + col,
                8 + row
            );
        }
    }
    assert!(!cpu.screen[8 * 64]);
}

#[test]
fn fx33_stores_bcd_of_vx_at_i() {
    let mut cpu = cpu_with_op(0xF033);
    cpu.i = 0x300;
    cpu.v[0] = 42;
    cpu.step();
    assert_eq!(cpu.memory[0x300], 0);
    assert_eq!(cpu.memory[0x301], 4);
    assert_eq!(cpu.memory[0x302], 2);
}

#[test]
fn fx1a_does_not_panic() {
    let mut cpu = cpu_with_op(0xF01A);
    cpu.step();
}
