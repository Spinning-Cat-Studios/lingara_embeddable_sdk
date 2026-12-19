#!/usr/bin/env bash
# check-toolchain-pins.sh's three modes, offline (ADR 18.12.26m §3).
#
# Fixture workflows and stand-in `gdlint` / `cargo` binaries are written to a
# temp directory, so the test needs no installed toolchain. CORE_MSRV is the
# repo's own (make/core.mk), so the fixtures name 1.87 as the MSRV job does.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
guard="$here/check-toolchain-pins.sh"

# Runs --workflows over one fixture; sets $code and leaves the output in $tmp/out.
run_workflows() {
  code=0
  bash "$guard" --workflows "$tmp/wf" 1.98.1 4.8.0 > "$tmp/out" 2>&1 || code=$?
}

# 18.12.26m AC1
# --workflows fails, naming file:line, on an @stable step, a toolchain: outside
# {pin, CORE_MSRV}, a ${{ … }} expression holding a foreign literal, a
# cargo +<v> run line outside the set, a `rustup default stable` and
# gdtoolkit==4.*; it passes a fixture holding only the pin, @1.87, CORE_MSRV and
# the expression `matrix.id == 'core' && '1.87' || '1.98.1'`.
test_a_floating_or_foreign_pin_fails_by_line() {
  local tmp; tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' RETURN
  mkdir -p "$tmp/wf"

  cat > "$tmp/wf/good.yml" <<'EOF'
jobs:
  a:
    steps:
      - uses: dtolnay/rust-toolchain@master
        with:
          toolchain: "1.98.1"
          components: clippy
      - uses: dtolnay/rust-toolchain@1.87
      - uses: dtolnay/rust-toolchain@master
        with:
          toolchain: 1.87
      - uses: dtolnay/rust-toolchain@master
        with:
          toolchain: ${{ matrix.id == 'core' && '1.87' || '1.98.1' }}
      - run: rustup default 1.98.1
      - run: cargo +1.98.1 publish --locked
      - run: pip install "gdtoolkit==4.8.0"
EOF
  run_workflows
  [ "$code" = 0 ] || { cat "$tmp/out"; echo "FAIL: the clean fixture exited $code, not 0"; return 1; }

  rm "$tmp/wf/good.yml"
  local case want
  # One case per line: the offending step line, `~`, the reason it must print
  # (`~` because an expression's `||` rules out `|`).
  while IFS='~' read -r case want; do
    printf 'jobs:\n  a:\n    steps:\n%s\n' "$case" > "$tmp/wf/bad.yml"
    run_workflows
    [ "$code" = 1 ] || { cat "$tmp/out"; echo "FAIL: '$case' exited $code, not 1"; return 1; }
    grep -qF -- "$tmp/wf/bad.yml:4: $want" "$tmp/out" ||
      { cat "$tmp/out"; echo "FAIL: '$case' is not named at bad.yml:4 with '$want'"; return 1; }
  done <<'EOF'
      - uses: dtolnay/rust-toolchain@stable~rust-toolchain@stable floats
      - uses: dtolnay/rust-toolchain@beta~rust-toolchain@beta floats
      - uses: dtolnay/rust-toolchain@1.100~rust-toolchain@1.100 floats
          toolchain: "1.100.0"~toolchain: 1.100.0, not 1.98.1 or 1.87
          toolchain: stable~toolchain: stable, not 1.98.1 or 1.87
          toolchain: "1.98.10"~toolchain: 1.98.10, not 1.98.1 or 1.87
          toolchain: ${{ matrix.id == 'core' && '1.87' || 'stable' }}~toolchain expression names stable
      - run: cargo +1.100.0 check~cargo +1.100.0, not 1.98.1 or 1.87
      - run: rustup default stable~rustup default stable, not 1.98.1 or 1.87
      - run: pip install "gdtoolkit==4.*"~gdtoolkit==4.* is not gdtoolkit==4.8.0
      - run: pip install gdtoolkit~gdtoolkit is not gdtoolkit==4.8.0
EOF
}

# 18.12.26m AC2
# --gdlint fails on a stand-in reporting `gdlint 4.5.0` against 4.8.0 and names
# the pip line, and passes one reporting `gdlint 4.8.0`.
test_a_gdlint_at_another_version_is_refused() {
  local tmp; tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' RETURN
  printf '#!/bin/sh\necho "gdlint 4.5.0"\n' > "$tmp/gdlint-old"
  printf '#!/bin/sh\necho "gdlint 4.8.0"\n' > "$tmp/gdlint-new"
  chmod +x "$tmp/gdlint-old" "$tmp/gdlint-new"

  local code=0
  bash "$guard" --gdlint "$tmp/gdlint-old" 4.8.0 > "$tmp/out" 2>&1 || code=$?
  [ "$code" = 1 ] || { cat "$tmp/out"; echo "FAIL: gdlint 4.5.0 exited $code, not 1"; return 1; }
  grep -qF 'pip install "gdtoolkit==4.8.0"' "$tmp/out" ||
    { cat "$tmp/out"; echo "FAIL: the refusal does not name the pip line"; return 1; }
  bash "$guard" --gdlint "$tmp/gdlint-new" 4.8.0 > "$tmp/out" 2>&1 ||
    { cat "$tmp/out"; echo "FAIL: gdlint 4.8.0 was refused"; return 1; }
}

# 18.12.26m AC9
# --cargo refuses a stand-in reporting `cargo 1.91.1` against 1.98.1, and passes
# one reporting `cargo 1.98.1`. The command is split, as `cargo +1.98.1` is.
test_a_cargo_at_another_version_is_refused() {
  local tmp; tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' RETURN
  printf '#!/bin/sh\n[ "$1" = +pin ] || exit 9\necho "cargo 1.91.1 (ea2d97820 2025-10-10)"\n' > "$tmp/cargo-old"
  printf '#!/bin/sh\n[ "$1" = +pin ] || exit 9\necho "cargo 1.98.1 (0123abcd 2026-08-01)"\n' > "$tmp/cargo-new"
  chmod +x "$tmp/cargo-old" "$tmp/cargo-new"

  local code=0
  bash "$guard" --cargo "$tmp/cargo-old +pin" 1.98.1 > "$tmp/out" 2>&1 || code=$?
  [ "$code" = 1 ] || { cat "$tmp/out"; echo "FAIL: cargo 1.91.1 exited $code, not 1"; return 1; }
  grep -qF "cargo 1.91.1" "$tmp/out" || { cat "$tmp/out"; echo "FAIL: the refusal does not name what ran"; return 1; }
  bash "$guard" --cargo "$tmp/cargo-new +pin" 1.98.1 > "$tmp/out" 2>&1 ||
    { cat "$tmp/out"; echo "FAIL: cargo 1.98.1 was refused"; return 1; }
  code=0
  bash "$guard" --cargo "$tmp/cargo-new +pin" 1.98 > "$tmp/out" 2>&1 || code=$?
  [ "$code" = 1 ] || { cat "$tmp/out"; echo "FAIL: 1.98.1 passed as 1.98"; return 1; }
}

test_a_floating_or_foreign_pin_fails_by_line
echo "✓ check_toolchain_pins_test.sh: test_a_floating_or_foreign_pin_fails_by_line"
test_a_gdlint_at_another_version_is_refused
echo "✓ check_toolchain_pins_test.sh: test_a_gdlint_at_another_version_is_refused"
test_a_cargo_at_another_version_is_refused
echo "✓ check_toolchain_pins_test.sh: test_a_cargo_at_another_version_is_refused"
