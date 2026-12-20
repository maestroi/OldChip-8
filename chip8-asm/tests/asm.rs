use chip8_asm::{assemble, assemble_with_origin, Diagnostic};

fn bytes(src: &str) -> Vec<u8> {
    assemble(src).unwrap().bytes
}

#[test]
fn encodes_every_instruction_family() {
    let src = "\
        CLS\n\
        RET\n\
        JP 0x234\n\
        CALL 0x345\n\
        SE V1, 0x42\n\
        SNE V2, 0x43\n\
        SE V3, V4\n\
        LD V5, 0x99\n\
        ADD V6, 0x01\n\
        LD V7, V8\n\
        OR V1, V2\n\
        AND V1, V2\n\
        XOR V1, V2\n\
        ADD V1, V2\n\
        SUB V1, V2\n\
        SHR V1, V2\n\
        SUBN V1, V2\n\
        SHL V1, V2\n\
        SNE V9, VA\n\
        LD I, 0x300\n\
        JP V0, 0x222\n\
        RND V1, 0xFF\n\
        DRW V1, V2, 5\n\
        SKP V3\n\
        SKNP V4\n\
        LD V5, DT\n\
        LD V6, K\n\
        LD DT, V7\n\
        LD ST, V8\n\
        ADD I, V9\n\
        LD F, VA\n\
        LD B, VB\n\
        LD [I], VC\n\
        LD VD, [I]\n\
        SYS 0x123\n";
    let expected: Vec<u8> = vec![
        0x00, 0xE0, 0x00, 0xEE, 0x12, 0x34, 0x23, 0x45, 0x31, 0x42, 0x42, 0x43, 0x53, 0x40, 0x65,
        0x99, 0x76, 0x01, 0x87, 0x80, 0x81, 0x21, 0x81, 0x22, 0x81, 0x23, 0x81, 0x24, 0x81, 0x25,
        0x81, 0x26, 0x81, 0x27, 0x81, 0x2E, 0x99, 0xA0, 0xA3, 0x00, 0xB2, 0x22, 0xC1, 0xFF, 0xD1,
        0x25, 0xE3, 0x9E, 0xE4, 0xA1, 0xF5, 0x07, 0xF6, 0x0A, 0xF7, 0x15, 0xF8, 0x18, 0xF9, 0x1E,
        0xFA, 0x29, 0xFB, 0x33, 0xFC, 0x55, 0xFD, 0x65, 0x01, 0x23,
    ];
    assert_eq!(bytes(src), expected);
}

#[test]
fn supports_labels_constants_data_and_comments() {
    let src = "\
        ; a small program\n\
        .org 0x200\n\
        SCREEN = 0x200 + 0x20\n\
        START: LD V0, 5          ; comment\n\
               LD I, sprite\n\
               DRW V0, V1, 3\n\
               JP START\n\
        sprite: .sprite ball, 0xF0, 0x90, 0xF0\n\
        tail: DB \"A\\n\", 0\n\
        words: DW 0x1234, START\n\
        pad: DS 2\n";
    let asm = assemble(src).unwrap();
    assert_eq!(
        &asm.bytes[..10],
        &[0x60, 0x05, 0xA2, 0x08, 0xD0, 0x13, 0x12, 0x00, 0xF0, 0x90]
    );
    assert_eq!(asm.symbols.get("SCREEN"), Some(&0x220));
    assert_eq!(asm.symbols.get("START"), Some(&0x200));
    assert_eq!(asm.symbols.get("SPRITE"), Some(&0x208));
    assert_eq!(asm.symbols.get("BALL"), Some(&0x208));
    assert_eq!(
        &asm.bytes[8..],
        &[0xF0, 0x90, 0xF0, b'A', b'\n', 0, 0x12, 0x34, 0x02, 0x00, 0, 0]
    );
    assert!(asm
        .source_map
        .iter()
        .any(|e| e.line == 4 && e.address == 0x200 && e.length == 2));
    assert!(asm
        .source_map
        .iter()
        .any(|e| e.line == 8 && e.address == 0x208));
}

#[test]
fn supports_alternate_constant_forms() {
    let src = "\
        .org 0x200\n\
        A .equ 3\n\
        .equ B, 4\n\
        C = A + B\n\
        LD V0, C\n";
    let asm = assemble(src).unwrap();
    assert_eq!(asm.bytes, vec![0x60, 0x07]);
    assert_eq!(asm.symbols.get("A"), Some(&3));
    assert_eq!(asm.symbols.get("B"), Some(&4));
    assert_eq!(asm.symbols.get("C"), Some(&7));
}

#[test]
fn deterministic_output_and_origin() {
    let src = ".org 0x200\nLD V0, 1\n";
    let a = assemble(src).unwrap();
    let b = assemble(src).unwrap();
    assert_eq!(a, b);
    let c = assemble_with_origin(".org 0x300\nLD V0, 1\n", 0x300).unwrap();
    assert_eq!(c.origin, 0x300);
    assert_eq!(c.bytes, vec![0x60, 0x01]);
}

#[test]
fn diagnostics_include_line_and_column() {
    let err = assemble("LD V0, 999\n").unwrap_err();
    assert_eq!(err.line, 1);
    assert_eq!(err.column, 8);
    assert!(err.message.contains("8 bits"), "{}", err);

    let err: Diagnostic = assemble("LD V0, 1\nNOPE V1\n").unwrap_err();
    assert_eq!(err.line, 2);
    assert_eq!(err.column, 1);
    assert!(err.message.contains("unknown mnemonic"));

    let err = assemble("LD V16, 1\n").unwrap_err();
    assert_eq!(err.line, 1);
    assert!(err.message.contains("invalid register"));

    let err = assemble("LD V0, missing\n").unwrap_err();
    assert_eq!(err.line, 1);
    assert!(err.message.contains("undefined symbol"));
}

#[test]
fn rejects_duplicate_symbols_and_bad_strings() {
    let err = assemble("foo:\nfoo:\nCLS\n").unwrap_err();
    assert!(err.message.contains("duplicate symbol"));
    let err = assemble("DB \"unterminated\n").unwrap_err();
    assert!(err.message.contains("unterminated string"));
}

#[test]
fn cli_writes_binary_and_map() {
    let dir = std::env::temp_dir().join(format!("chip8-asm-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("p.asm");
    let out = dir.join("p.ch8");
    let map = dir.join("p.json");
    std::fs::write(&src, ".org 0x200\nstart: LD V0, 1\nJP start\n").unwrap();
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_chip8-asm"))
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .arg("--map")
        .arg(&map)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(std::fs::read(&out).unwrap(), vec![0x60, 0x01, 0x12, 0x00]);
    let json = std::fs::read_to_string(&map).unwrap();
    assert!(json.contains("\"START\": 512"));
    assert!(json.contains("\"source_map\""));
}

#[test]
fn cli_reports_its_package_version() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_chip8-asm"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        stdout.trim(),
        format!("chip8-asm {}", env!("CARGO_PKG_VERSION"))
    );
}
