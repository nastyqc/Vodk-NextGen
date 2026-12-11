// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

fn main() {
    println!("cargo:rerun-if-changed=winmm-exports.txt");
    let names: Vec<&str> = include_str!("winmm-exports.txt").lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut asm = String::from(".text\n");
    let mut drectve = String::new();
    for (i, n) in names.iter().enumerate() {
        asm += &format!(
            ".globl {n}\n.p2align 4\n{n}:\n    mov rax, qword ptr [rip + {{slots}} + {o}]\n    test rax, rax\n    jz 5f\n    jmp rax\n5:\n    mov r10d, {i}\n    jmp ws_winmm_first\n",
            o = i * 8
        );
        drectve += &format!(" /EXPORT:{n}");
    }
    asm += ".p2align 4\n.seh_proc ws_winmm_first\nws_winmm_first:\n    push rcx\n    .seh_pushreg rcx\n    push rdx\n    .seh_pushreg rdx\n    push r8\n    .seh_pushreg r8\n    push r9\n    .seh_pushreg r9\n    sub rsp, 0x68\n    .seh_stackalloc 0x68\n    .seh_endprologue\n    movdqu xmmword ptr [rsp + 0x20], xmm0\n    movdqu xmmword ptr [rsp + 0x30], xmm1\n    movdqu xmmword ptr [rsp + 0x40], xmm2\n    movdqu xmmword ptr [rsp + 0x50], xmm3\n    mov ecx, r10d\n    call {resolve}\n    movdqu xmm0, xmmword ptr [rsp + 0x20]\n    movdqu xmm1, xmmword ptr [rsp + 0x30]\n    movdqu xmm2, xmmword ptr [rsp + 0x40]\n    movdqu xmm3, xmmword ptr [rsp + 0x50]\n    add rsp, 0x68\n    pop r9\n    pop r8\n    pop rdx\n    pop rcx\n    jmp rax\n.seh_endproc\n";
    let names_src: Vec<String> = names.iter().map(|n| format!("c\"{n}\"")).collect();
    let bytes: Vec<String> = drectve.bytes().map(|b| b.to_string()).collect();
    let src = format!(
        "pub const WINMM_COUNT: usize = {count};\n\
         pub static WINMM_NAMES: [&core::ffi::CStr; {count}] = [{names}];\n\
         #[used]\n#[unsafe(link_section = \".drectve\")]\nstatic WINMM_EXPORTS: [u8; {nb}] = [{bytes}];\n\
         core::arch::global_asm!({asm:?}, resolve = sym winmm_resolve, slots = sym WINMM_SLOTS);\n",
        count = names.len(),
        names = names_src.join(", "),
        nb = bytes.len(),
        bytes = bytes.join(","),
    );
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("winmm_stubs.rs"), src).unwrap();
    version_info();
}

fn version_info() {
    println!("cargo:rerun-if-env-changed=WORLDSMITH_VERSION");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let v = std::env::var("WORLDSMITH_VERSION").unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
    let mut n: Vec<u16> = v.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect();
    n.resize(4, 0);
    let rc = format!(
        r#"1 VERSIONINFO
FILEVERSION {a},{b},{c},{d}
PRODUCTVERSION {a},{b},{c},{d}
FILEOS 0x40004
FILETYPE 2
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "worldsmithh"
      VALUE "FileDescription", "worldsmith: in-game trainer menu (game mod)"
      VALUE "FileVersion", "{v}"
      VALUE "InternalName", "worldsmith"
      VALUE "LegalCopyright", "worldsmith by worldsmithh and contributors, GPL-3.0-or-later"
      VALUE "OriginalFilename", "worldsmith.dll"
      VALUE "ProductName", "worldsmith"
      VALUE "ProductVersion", "{v}"
      VALUE "Comments", "Source: https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        a = n[0],
        b = n[1],
        c = n[2],
        d = n[3]
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let (src, res) = (out.join("version.rc"), out.join("version.res"));
    std::fs::write(&src, rc).unwrap();
    let Some(tool) = rc_exe() else {
        println!("cargo:warning=rc.exe (Windows SDK) not found: DLL built without version info");
        return;
    };
    match std::process::Command::new(tool).arg("/nologo").arg("/fo").arg(&res).arg(&src).status() {
        Ok(s) if s.success() => println!("cargo:rustc-cdylib-link-arg={}", res.display()),
        _ => println!("cargo:warning=rc.exe failed: DLL built without version info"),
    }
}

fn rc_exe() -> Option<std::path::PathBuf> {
    if let Some(rc) = std::env::var_os("RC") {
        return Some(rc.into());
    }
    let pf = std::env::var_os("ProgramFiles(x86)")?;
    let bin = std::path::Path::new(&pf).join(r"Windows Kits\10\bin");
    let mut dirs: Vec<_> = std::fs::read_dir(bin).ok()?.flatten().map(|e| e.path()).filter(|p| p.join(r"x64\rc.exe").is_file()).collect();
    dirs.sort();
    dirs.pop().map(|d| d.join(r"x64\rc.exe"))
}
