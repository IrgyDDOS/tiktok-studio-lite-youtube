# Contributing to TikTok LIVE Studio Lite

Thank you for contributing! Please review the ground rules below before opening a pull request.

## Prerequisites

- **OS**: Windows 10/11 x64
- **Rust**: Stable toolchain >= 1.88 (Edition 2024 + `let_chains`; `rust-toolchain.toml` configures `rustfmt` and `clippy`)
- **Node.js**: 20+ (used for bridge unit tests and `npm ci --omit=dev` packaging)

## Hard Rules

1. **No proprietary binaries**: Never commit TikTok/ByteDance executables, `.dll`, `.node`, `.asar`, `.pak`, `.ico`, or generated `mediasdk_proto.json` files.
2. **Preserve attribution and provenance**: Do not alter `LICENSE` (GPL-3.0-only), `NOTICE`, provenance comments (`port of`, `mirrors`, `verified from main-bundle.js`), or `reference-js/rust/*/recorded-from.json` and `cases.jsonl` fixtures.
3. **Document every `unsafe` block**: `[workspace.lints.clippy]` enforces `undocumented_unsafe_blocks`. Every `unsafe` block must explain the exact memory/FFI invariants it relies on.
4. **Conventional Commits**: Prefix commits with `feat:`, `fix:`, `security:`, `reliability:`, `refactor:`, `chore:`, or `docs:`.

## Local Verification Checklist

Run all checks before submitting a PR:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

foreach ($crate in @("auto-adapt-rs", "bandwidth-probe-rs", "ingest-selector-rs")) {
  Push-Location "reference-js\rust\$crate"
  cargo fmt -- --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  Pop-Location
}

Push-Location bridge; node --test; Pop-Location
Push-Location reference-js; node --test test/bandwidth_and_adapt.test.js test/ingest_selector.test.js; Pop-Location
```

To build the single-file Windows installer:

```powershell
.\scripts\build_setup.ps1
```
