//! The static build of `ya-line`, which the AppImage ships, needs no program interpreter and no shared
//! libraries.
//!
//! `scripts/check` builds it for the musl target and runs this test with `YA_LINE_STATIC_BINARY`
//! naming the result. Run alone, the test is ignored rather than passed.

#[test]
#[ignore = "needs the static build; scripts/check runs it with YA_LINE_STATIC_BINARY set"]
fn the_release_binary_has_no_dynamic_dependencies() {
    let path = std::env::var("YA_LINE_STATIC_BINARY")
        .expect("YA_LINE_STATIC_BINARY names the built binary");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let elf = Elf::parse(&bytes).expect("a 64-bit little-endian ELF file");
    assert!(
        !elf.has_interpreter,
        "{path} asks for a program interpreter"
    );
    assert_eq!(elf.needed, 0, "{path} needs shared libraries");
    let run = std::process::Command::new(&path)
        .arg("--version")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert!(String::from_utf8_lossy(&run.stdout).starts_with("ya-line "));
}

/// Just enough of an ELF reader to answer the question.
struct Elf {
    has_interpreter: bool,
    needed: usize,
}

impl Elf {
    fn parse(b: &[u8]) -> Option<Self> {
        const PT_DYNAMIC: u32 = 2;
        const PT_INTERP: u32 = 3;
        const DT_NEEDED: u64 = 1;
        if b.get(..4)? != b"\x7fELF" || *b.get(4)? != 2 || *b.get(5)? != 1 {
            return None;
        }
        let u16_at = |o: usize| Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?));
        let u32_at = |o: usize| Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?));
        let u64_at = |o: usize| Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?));
        let phoff = usize::try_from(u64_at(0x20)?).ok()?;
        let phentsize = usize::from(u16_at(0x36)?);
        let phnum = usize::from(u16_at(0x38)?);
        let mut elf = Self {
            has_interpreter: false,
            needed: 0,
        };
        for i in 0..phnum {
            let ph = phoff + i * phentsize;
            match u32_at(ph)? {
                PT_INTERP => elf.has_interpreter = true,
                PT_DYNAMIC => {
                    let offset = usize::try_from(u64_at(ph + 0x08)?).ok()?;
                    let size = usize::try_from(u64_at(ph + 0x20)?).ok()?;
                    for entry in (offset..offset + size).step_by(16) {
                        if u64_at(entry)? == DT_NEEDED {
                            elf.needed += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        Some(elf)
    }
}
