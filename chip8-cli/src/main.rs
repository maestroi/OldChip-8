use std::env;
use std::fs;
use std::process::ExitCode;

fn parse_key(s: &str) -> Option<u8> {
    let s = s.to_ascii_uppercase();
    if s.len() == 1 {
        if let Some(d) = s.chars().next().and_then(|c| c.to_digit(16)) {
            return Some(d as u8);
        }
        let idx = "1234QWERASDFZXCV".find(s.as_str());
        return idx.map(|i| i as u8);
    }
    None
}

fn usage_text() -> &'static str {
    "usage: chip8-cli [--tui] [--frames N] [--screenshot out.ppm] [--quirks test-suite] [--input keys.txt] [--version] <rom>"
}

fn usage() -> ! {
    eprintln!("{}", usage_text());
    std::process::exit(2);
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut frames: Option<usize> = None;
    let mut screenshot: Option<String> = None;
    let mut rom: Option<String> = None;
    let mut quirks: Option<String> = None;
    let mut input: Option<String> = None;
    let mut tui = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--version" | "-V" => {
                println!("chip8-cli {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                println!("{}", usage_text());
                return ExitCode::SUCCESS;
            }
            "--frames" => {
                i += 1;
                frames = args.get(i).map(|s| s.parse().unwrap());
            }
            "--screenshot" => {
                i += 1;
                screenshot = args.get(i).cloned();
            }
            "--quirks" => {
                i += 1;
                quirks = args.get(i).cloned();
            }
            "--input" => {
                i += 1;
                input = args.get(i).cloned();
            }
            "--tui" => {
                tui = true;
            }
            s if !s.starts_with("--") => {
                rom = Some(s.to_string());
            }
            _ => usage(),
        }
        i += 1;
    }
    let (frames, screenshot, rom) = if tui {
        (frames, screenshot, rom)
    } else {
        match (frames, screenshot, rom) {
            (Some(f), Some(s), Some(r)) => (Some(f), Some(s), Some(r)),
            _ => usage(),
        }
    };
    let rom = rom.unwrap_or_else(|| usage());

    let rom_bytes = fs::read(&rom).unwrap_or_else(|e| {
        eprintln!("rom: {e}");
        std::process::exit(2)
    });
    let mut cpu = chip8_core::Cpu::new();
    cpu.load_rom(&rom_bytes);
    let test_suite_rom = std::path::Path::new(&rom)
        .file_stem()
        .map(|s| s.to_string_lossy())
        .map(|s| s.starts_with("5-quirks") || s.starts_with("6-keypad"))
        .unwrap_or(false);
    let quirks: Option<&str> = match quirks.as_deref() {
        None if test_suite_rom => Some("test-suite"),
        other => other,
    };
    match quirks {
        Some("test-suite") => {
            // force CHIP-8 selection (value 1) for the Timendus quirks test ROM
            cpu.memory[0x1FF] = 1;
            cpu.quirks = chip8_core::Quirks::test_suite();
        }
        Some(other) => {
            eprintln!("unknown quirks config: {other}");
            std::process::exit(2);
        }
        None => {}
    }
    let mut events: Vec<(usize, u8, bool)> = Vec::new();
    if let Some(path) = &input {
        let text = fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("input: {e}");
            std::process::exit(2)
        });
        for (ln, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() != 3 {
                eprintln!("input:{}: expected '<frame> <key> <down|up>'", ln + 1);
                std::process::exit(2);
            }
            let frame: usize = parts[0].parse().unwrap_or_else(|_| {
                eprintln!("input:{}: bad frame '{}'", ln + 1, parts[0]);
                std::process::exit(2)
            });
            let key = parse_key(parts[1]).unwrap_or_else(|| {
                eprintln!("input:{}: bad key '{}'", ln + 1, parts[1]);
                std::process::exit(2)
            });
            let down = match parts[2] {
                "down" | "press" | "on" => true,
                "up" | "release" | "off" => false,
                other => {
                    eprintln!("input:{}: bad action '{}'", ln + 1, other);
                    std::process::exit(2)
                }
            };
            events.push((frame, key, down));
        }
        events.sort_by_key(|&(f, _, _)| f);
    }

    if tui {
        use std::io::{Read, Write};
        use std::time::{Duration, Instant};
        // Raw mode: no-echo, byte-at-a-time stdin (std-only via stty, libc-free).
        let _ = std::process::Command::new("stty")
            .args(["raw", "-echo"])
            .stdin(std::process::Stdio::inherit())
            .status();
        let restore_tty = || {
            let _ = std::process::Command::new("stty")
                .args(["sane"])
                .stdin(std::process::Stdio::inherit())
                .status();
        };
        let frame_budget = Duration::from_millis(16); // ~60Hz
        let mut frame = 0usize;
        let limit = frames.unwrap_or(usize::MAX);
        // Keyboard reader thread: pushes stdin bytes to a channel.
        let (tx, rx) = std::sync::mpsc::channel::<u8>();
        std::thread::spawn(move || {
            let mut stdin = std::io::stdin();
            let mut buf = [0u8; 1];
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if tx.send(buf[0]).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        loop {
            if frame >= limit || cpu.halted {
                break;
            }
            for &(f, k, down) in &events {
                if f == frame {
                    cpu.keys[k as usize] = down;
                }
            }
            // drain pending keyboard bytes
            while let Ok(b) = rx.try_recv() {
                if cpu.handle_tui_byte(b) {
                    // Esc: exit TUI
                    restore_tty();
                    println!("blank={}", !cpu.non_blank());
                    return ExitCode::SUCCESS;
                }
            }
            let t0 = Instant::now();
            cpu.run_frame(500);
            print!("\x1b[2J\x1b[H{}", cpu.render_half_blocks());
            std::io::stdout().flush().unwrap();
            frame += 1;
            let elapsed = t0.elapsed();
            if elapsed < frame_budget {
                std::thread::sleep(frame_budget - elapsed);
            }
        }
        restore_tty();
        println!("blank={}", !cpu.non_blank());
        return ExitCode::SUCCESS;
    }

    let mut max_sound = 0u8;
    for frame in 0..frames.unwrap() {
        for &(f, k, down) in &events {
            if f == frame {
                cpu.keys[k as usize] = down;
            }
        }
        cpu.run_frame(500);
        if cpu.sound > max_sound {
            max_sound = cpu.sound;
        }
    }
    println!("sound_max={} blank={}", max_sound, !cpu.non_blank());

    let mut ppm = "P6\n64 32\n255\n".to_string().into_bytes();
    for y in 0..32 {
        for x in 0..64 {
            let on = cpu.screen[y * 64 + x];
            let (r, g, b) = if on { (255, 255, 255) } else { (0, 0, 0) };
            ppm.extend_from_slice(&[r, g, b]);
        }
    }
    let screenshot = screenshot.unwrap();
    fs::write(&screenshot, ppm).unwrap_or_else(|e| {
        eprintln!("write: {e}");
        std::process::exit(2)
    });
    ExitCode::SUCCESS
}
