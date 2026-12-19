#!/usr/bin/env bash
# The toolchain a lane lints on is the one CI does (ADR 18.12.26m §3).
#
#   check-toolchain-pins.sh --workflows <dir> <rust> <gdtoolkit>
#   check-toolchain-pins.sh --gdlint <binary> <gdtoolkit>
#   check-toolchain-pins.sh --cargo "<cmd>" <rust>
#
# Every mode prints each offence (`file:line: why` for --workflows) and exits 1
# on any; a usage error exits 2.
#
# The Rust toolchains a workflow may name are exactly {<rust>, CORE_MSRV}.
# CORE_MSRV is read from make/core.mk's `CORE_MSRV :=` line, never hard-coded
# and never taken from the workflow being checked, so a workflow cannot vouch
# for itself.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"

usage() {
  echo "usage: $0 --workflows <dir> <rust> <gdtoolkit> | --gdlint <binary> <gdtoolkit> | --cargo \"<cmd>\" <rust>" >&2
  exit 2
}

core_msrv() {
  local msrv
  msrv="$(sed -n 's/^CORE_MSRV[[:space:]]*:=[[:space:]]*\([^[:space:]]*\).*/\1/p' "$root/make/core.mk" | head -n 1)"
  [ -n "$msrv" ] || { echo "check-toolchain-pins: no 'CORE_MSRV :=' line in make/core.mk" >&2; exit 2; }
  echo "$msrv"
}

# One awk pass over every workflow line. Literal values are compared as whole
# strings, so 1.98.10 is not 1.98.1.
check_workflows() {
  local dir="$1" rust="$2" gdtoolkit="$3" msrv files
  [ -d "$dir" ] || { echo "check-toolchain-pins: no such directory: $dir" >&2; exit 2; }
  msrv="$(core_msrv)"
  files="$(find "$dir" -maxdepth 1 -type f \( -name '*.yml' -o -name '*.yaml' \) | sort)"
  [ -n "$files" ] || { echo "check-toolchain-pins: no workflows under $dir" >&2; exit 2; }
  # shellcheck disable=SC2086 # one path per line, none with spaces
  # The single quote arrives as q, and the patterns that need it are strings:
  # awks disagree on \x27 inside a regex literal.
  awk -v rust="$rust" -v msrv="$msrv" -v gd="$gdtoolkit" -v q="'" '
    BEGIN {
      tok = "[^[:space:]\"" q "]"
      lit_re = q "[^" q "]*" q
      toolchain_ref_re = "rust-toolchain@" tok "+"
      default_re = "rustup default[[:space:]]+" tok "+"
      cargo_re = "cargo \\+" tok "+"
      gdtoolkit_re = "gdtoolkit" tok "*"
    }
    function allowed(v) { return v == rust || v == msrv }
    function bad(why) { printf "%s:%d: %s\n", FILENAME, FNR, why; failed = 1 }
    function unquote(v) {
      sub(/^[[:space:]]+/, "", v); sub(/[[:space:]]+(#.*)?$/, "", v)
      if (length(v) > 1 && (v ~ /^".*"$/ || (substr(v, 1, 1) == q && substr(v, length(v), 1) == q)))
        v = substr(v, 2, length(v) - 2)
      return v
    }
    # A ${{ … }} expression passes only if every quoted literal it can yield is
    # allowed. A literal compared with == or != (the `core` in
    # `matrix.id == '\''core'\''`) is an operand, never a toolchain, so it is skipped.
    function check_expression(v,   rest, before, lit, n) {
      rest = v; n = 0
      while (match(rest, lit_re)) {
        lit = substr(rest, RSTART + 1, RLENGTH - 2)
        before = substr(rest, 1, RSTART - 1)
        rest = substr(rest, RSTART + RLENGTH)
        if (before ~ /[!=]=[[:space:]]*$/) continue
        n++
        if (!allowed(lit)) bad("toolchain expression names " lit ", not " rust " or " msrv)
      }
      if (n == 0) bad("toolchain expression holds no literal toolchain: " v)
    }
    {
      line = $0
      if (match(line, toolchain_ref_re)) {
        ref = substr(line, RSTART + 15, RLENGTH - 15)
        if (ref != "master" && !allowed(ref))
          bad("rust-toolchain@" ref " floats or names another toolchain; use @master with toolchain: \"" rust "\"")
      }
      if (match(line, /^[[:space:]]*toolchain:/)) {
        v = unquote(substr(line, RLENGTH + 1))
        if (v ~ /\$\{\{/) check_expression(v)
        else if (!allowed(v)) bad("toolchain: " v ", not " rust " or " msrv)
      }
      if (match(line, default_re)) {
        v = substr(line, RSTART, RLENGTH); sub(/^rustup default[[:space:]]+/, "", v)
        if (!allowed(v)) bad("rustup default " v ", not " rust " or " msrv)
      }
      rest = line
      while (match(rest, cargo_re)) {
        v = substr(rest, RSTART + 7, RLENGTH - 7)
        if (!allowed(v)) bad("cargo +" v ", not " rust " or " msrv)
        rest = substr(rest, RSTART + RLENGTH)
      }
      rest = line
      while (match(rest, gdtoolkit_re)) {
        spec = substr(rest, RSTART, RLENGTH)
        if (spec != "gdtoolkit==" gd) bad(spec " is not gdtoolkit==" gd)
        rest = substr(rest, RSTART + RLENGTH)
      }
    }
    END { exit failed }
  ' $files
}

check_gdlint() {
  local bin="$1" want="$2" got
  got="$("$bin" --version 2>&1 | head -n 1)" || true
  if [ "$got" != "gdlint $want" ]; then
    echo "check-toolchain-pins: $bin --version says '${got:-nothing}', not 'gdlint $want'"
    echo "  fix: pip install \"gdtoolkit==$want\""
    return 1
  fi
}

check_cargo() {
  local cmd="$1" want="$2" got
  # shellcheck disable=SC2086 # the command is `cargo +<toolchain>`, split on purpose
  got="$($cmd --version 2>&1 | head -n 1)" || true
  case "$got" in
    "cargo $want" | "cargo $want "*) ;;
    *)
      echo "check-toolchain-pins: '$cmd --version' says '${got:-nothing}', not cargo $want"
      echo "  a CARGO from the environment, or a cargo on PATH that is not rustup's proxy, runs another toolchain"
      return 1
      ;;
  esac
}

[ $# -ge 1 ] || usage
case "$1" in
  --workflows) [ $# -eq 4 ] || usage; check_workflows "$2" "$3" "$4" ;;
  --gdlint) [ $# -eq 3 ] || usage; check_gdlint "$2" "$3" ;;
  --cargo) [ $# -eq 3 ] || usage; check_cargo "$2" "$3" ;;
  *) usage ;;
esac
