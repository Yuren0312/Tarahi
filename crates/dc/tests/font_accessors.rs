//! The font accessors dc-ui reads its vendored faces through (#546,
//! #539). Each accessor must hand back exactly the bytes of its
//! const, so the consumer sees the same face whichever form it
//! references.
//!
//! The byte-equality checks cannot see duplication: extra copies of
//! a face appear only when dc-ui references the const (or the font
//! file) cross-crate, or when a multi-CGU release build
//! re-materializes a const per unit. So the guards below pin the
//! source shape that prevents each duplication path:
//!
//! - dc-ui must not name a face const (`dc::VAZIRMATN_REGULAR`, …)
//!   nor `include_bytes!` a file under `dc/assets/fonts` — either
//!   form re-embeds the bytes in dc-ui's objects;
//! - every accessor must stay `#[inline(never)]`, keeping its body —
//!   and therefore the bytes — inside dc;
//! - the release profile must keep dc at one codegen unit, so the
//!   consts materialize once within dc itself (#539).

use std::fs;
use std::path::{Path, PathBuf};

/// One guard row: the accessor's name, the function, and the const's
/// bytes.
type AccessorRow = (&'static str, fn() -> &'static [u8], &'static [u8]);

/// One row per vendored face dc exposes to cross-crate consumers.
/// The const's name is the accessor's name uppercased, which is the
/// needle the cross-crate guard searches dc-ui for. A face added
/// without its row here is unguarded — add the row in the same
/// change.
const ACCESSORS: &[AccessorRow] = &[
    ("carlito_regular", dc::carlito_regular, dc::CARLITO_REGULAR),
    ("carlito_bold", dc::carlito_bold, dc::CARLITO_BOLD),
    ("carlito_italic", dc::carlito_italic, dc::CARLITO_ITALIC),
    (
        "carlito_bold_italic",
        dc::carlito_bold_italic,
        dc::CARLITO_BOLD_ITALIC,
    ),
    (
        "vazirmatn_regular",
        dc::vazirmatn_regular,
        dc::VAZIRMATN_REGULAR,
    ),
    ("vazirmatn_bold", dc::vazirmatn_bold, dc::VAZIRMATN_BOLD),
    (
        "noto_sans_sc_regular",
        dc::noto_sans_sc_regular,
        dc::NOTO_SANS_SC_REGULAR,
    ),
    (
        "noto_sans_sc_bold",
        dc::noto_sans_sc_bold,
        dc::NOTO_SANS_SC_BOLD,
    ),
    (
        "noto_sans_jp_regular",
        dc::noto_sans_jp_regular,
        dc::NOTO_SANS_JP_REGULAR,
    ),
    (
        "noto_sans_jp_bold",
        dc::noto_sans_jp_bold,
        dc::NOTO_SANS_JP_BOLD,
    ),
    (
        "noto_sans_kr_regular",
        dc::noto_sans_kr_regular,
        dc::NOTO_SANS_KR_REGULAR,
    ),
    (
        "noto_sans_kr_bold",
        dc::noto_sans_kr_bold,
        dc::NOTO_SANS_KR_BOLD,
    ),
];

#[test]
fn font_accessors_return_the_const_bytes() {
    for &(name, accessor, bytes) in ACCESSORS {
        assert_eq!(
            accessor(),
            bytes,
            "accessor `{name}` diverged from its const"
        );
    }
}

#[test]
fn dc_ui_does_not_reference_face_consts_cross_crate() {
    for file in dc_ui_sources() {
        let src =
            fs::read_to_string(&file).unwrap_or_else(|e| panic!("read {}: {e}", file.display()));
        for &(name, _, _) in ACCESSORS {
            let needle = format!("dc::{}", name.to_uppercase());
            assert!(
                !src.contains(&needle),
                "{} references `{needle}`; use the dc accessor so the face is not re-embedded (#546)",
                file.display()
            );
        }
    }
}

#[test]
fn dc_ui_does_not_include_dc_font_files() {
    // The other re-embedding form: textedit.rs included the Carlito
    // set straight from dc/assets/fonts before the accessors existed
    // (#539). dc-ui's own chrome faces (assets/fonts/opensans) are
    // its business; dc's vendored faces are not.
    for file in dc_ui_sources() {
        let src =
            fs::read_to_string(&file).unwrap_or_else(|e| panic!("read {}: {e}", file.display()));
        for (idx, line) in src.lines().enumerate() {
            assert!(
                !(line.contains("include_bytes!") && line.contains("dc/assets/fonts")),
                "{}:{} includes a dc font file directly; read it through a dc accessor (#539/#546): {line}",
                file.display(),
                idx + 1
            );
        }
    }
}

#[test]
fn font_accessors_are_inline_never() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
    let src = fs::read_to_string(&lib).expect("read dc lib.rs");
    for &(name, _, _) in ACCESSORS {
        let sig = format!("pub fn {name}() -> &'static [u8]");
        let pos = src
            .find(&sig)
            .unwrap_or_else(|| panic!("accessor `{name}` missing from dc/src/lib.rs"));
        let head = &src[..pos];
        let attr_ok = head.trim_end().lines().last().map(str::trim) == Some("#[inline(never)]");
        assert!(
            attr_ok,
            "accessor `{name}` must be annotated #[inline(never)] (#546)"
        );
    }
}

#[test]
fn release_profile_compiles_dc_as_one_codegen_unit() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let src = fs::read_to_string(&workspace).expect("read workspace Cargo.toml");
    let mut in_dc_release = false;
    let mut pinned = false;
    for line in src.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_dc_release = line == "[profile.release.package.dc]";
            continue;
        }
        if in_dc_release && line == "codegen-units = 1" {
            pinned = true;
        }
    }
    assert!(
        pinned,
        "workspace Cargo.toml must keep [profile.release.package.dc] codegen-units = 1 — \
         a multi-CGU release build re-embeds every vendored font const per unit (#539)"
    );
}

/// Every `.rs` file under dc-ui/src, recursively — the cross-crate
/// guards scan all of them, not just today's known consumers
/// (theme.rs, textedit.rs).
fn dc_ui_sources() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display())) {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dc-ui/src");
    let mut out = Vec::new();
    walk(&root, &mut out);
    assert!(!out.is_empty(), "no sources found under {}", root.display());
    out
}
