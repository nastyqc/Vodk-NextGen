// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

fn gamedata() {
    const MISSING: &str = "0x4000_0000_0000_0000";
    let core = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let data = core.join("data");
    println!("cargo:rerun-if-changed={}", data.display());
    let current = std::fs::read_to_string(data.join("current")).expect("core/data/current: the game build to compile for");
    let build = current.trim();
    let dir = data.join(build);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|x| x == "tsv")).collect();
    files.sort();
    let mut out = format!("pub const BUILD: &str = {build:?};\n");
    let mut names = BTreeMap::new();
    let mut missing = Vec::new();
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let fname = path.file_name().unwrap().to_string_lossy().into_owned();
        for (i, line) in std::fs::read_to_string(path).unwrap().lines().enumerate() {
            let fail = |why: &str| -> ! { panic!("data/{build}/{fname}:{}: {why}", i + 1) };
            let line = line.trim_end();
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let col: Vec<&str> = line.split('\t').collect();
            let (kind, name, value) = match col[..] {
                [k, n, v, ..] => (k.trim(), n.trim(), v.trim()),
                _ => fail("needs kind, name and value, tab-separated"),
            };
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                fail("the name must be UPPER_CASE");
            }
            if let Some(prev) = names.insert(name.to_string(), fname.clone()) {
                fail(&format!("{name} is defined twice (also in {prev})"));
            }
            let withheld = value.starts_with('-');
            if withheld {
                missing.push(name.to_string());
            }
            let num = |v: &str| -> u64 {
                let v = v.replace('_', "");
                let r = match v.strip_prefix("0x") {
                    Some(h) => u64::from_str_radix(h, 16),
                    None => v.parse(),
                };
                r.unwrap_or_else(|_| fail(&format!("{v:?} is not a number")))
            };
            match kind {
                "addr" | "off" | "num" | "hash" => {
                    let v = if !withheld {
                        format!("{:#x}", num(value))
                    } else if kind == "hash" {
                        "0".into()
                    } else if kind == "off" {
                        "0x4000".into()
                    } else {
                        MISSING.into()
                    };
                    writeln!(out, "pub const {name}: u64 = {v};").unwrap();
                }
                "bytes" => {
                    let bytes: Vec<String> = if withheld {
                        let n: usize = value[1..].parse().unwrap_or_else(|_| fail("a withheld bytes value is -<count>"));
                        vec!["0".into(); n]
                    } else {
                        value.split_whitespace().map(|b| format!("0x{:02x}", u8::from_str_radix(b, 16).unwrap_or_else(|_| fail(&format!("{b:?} is not a hex byte"))))).collect()
                    };
                    writeln!(out, "pub const {name}: [u8; {}] = [{}];", bytes.len(), bytes.join(", ")).unwrap();
                }
                _ => fail("kind must be addr, off, hash, num or bytes"),
            }
        }
    }
    let src = core.join("src");
    let mut uses: BTreeMap<String, (bool, Vec<String>)> = BTreeMap::new();
    for e in std::fs::read_dir(&src).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", p.display());
        let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&p).unwrap();
        let idents = |after: &str| -> Vec<String> {
            text.match_indices(after).map(|(k, _)| text[k + after.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>()).filter(|s| !s.is_empty()).collect()
        };
        let lacks = idents("gd::").iter().any(|n| missing.contains(n));
        let mut deps = idents("crate::");
        for (k, _) in text.match_indices("crate::{") {
            let rest = &text[k + 8..];
            let group = &rest[..rest.find('}').unwrap_or(0)];
            deps.extend(group.split(',').map(|s| s.trim().split("::").next().unwrap_or("").to_string()));
        }
        uses.insert(stem, (lacks, deps));
    }
    let mut off: Vec<String> = uses.iter().filter(|(_, (l, _))| *l).map(|(k, _)| k.clone()).collect();
    loop {
        let more: Vec<String> = uses.iter().filter(|(k, (_, d))| !off.contains(k) && d.iter().any(|m| off.contains(m))).map(|(k, _)| k.clone()).collect();
        if more.is_empty() {
            break;
        }
        off.extend(more);
    }
    off.sort();
    writeln!(out, "/// Names whose values this build does not have (the private file is not here).\npub const MISSING: &[&str] = &{missing:?};").unwrap();
    writeln!(out, "/// Modules that are off for want of game data.\npub const MODULES_OFF: &[&str] = &{off:?};").unwrap();
    println!("cargo:rustc-check-cfg=cfg(gd_withheld)");
    if !missing.is_empty() {
        println!("cargo:rustc-cfg=gd_withheld");
    }
    let path = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("gamedata.rs");
    std::fs::write(path, out).unwrap();
}

fn main() {
    gamedata();
    println!("cargo:rerun-if-env-changed=WORLDSMITH_TRANSLATIONS");
    let dir = std::env::var_os("WORLDSMITH_TRANSLATIONS").map(PathBuf::from).unwrap_or_else(|| {
        let core = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
        [core.join("../translations"), core.join("../../worldsmith-public/translations")].into_iter().find(|d| d.is_dir()).unwrap_or_else(|| core.join("../translations"))
    });
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect(),
        Err(e) => {
            println!("cargo:warning=no translations ({}: {e}): English only", dir.display());
            Vec::new()
        }
    };
    files.sort();

    let mut out = String::from("pub static LANGS: &[Lang] = &[\n");
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let code = path.file_stem().unwrap().to_string_lossy().into_owned();
        if code.eq_ignore_ascii_case("en") {
            continue;
        }
        let fail = |why: String| -> ! { panic!("translations/{code}.toml: {why}") };
        if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            fail("the file name must be a language code such as de or zh-CN".into());
        }
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| fail(e.to_string()));
        let doc: toml::Table = text.parse().unwrap_or_else(|e: toml::de::Error| fail(e.to_string()));
        let field = |k: &str| doc.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let name = field("language");
        if name.is_empty() {
            fail("needs language = \"<the language's own name>\"".into());
        }
        let Some(table) = doc.get("strings").and_then(|v| v.as_table()) else { fail("needs a [strings] table".into()) };
        let mut strings = BTreeMap::new();
        for (k, v) in table {
            let Some(v) = v.as_str() else { fail(format!("{k:?}: the translation must be text in quotes")) };
            if !v.trim().is_empty() {
                strings.insert(k.as_str(), v);
            }
        }
        writeln!(out, "    Lang {{ code: {code:?}, name: {name:?}, font: {:?}, strings: &[", field("font")).unwrap();
        for (k, v) in strings {
            writeln!(out, "        ({k:?}, {v:?}),").unwrap();
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("lang_data.rs");
    std::fs::write(dest, out).unwrap();
}
