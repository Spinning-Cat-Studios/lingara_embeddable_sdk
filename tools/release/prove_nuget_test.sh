#!/usr/bin/env bash
# prove-nuget.sh's verdicts, offline (ADR 23.12.26c).
#
# The script is copied beside a stub prove-install.sh and a stub probe.sh, with
# a stub curl and gh on PATH, so no test needs a network or .NET. Each stub
# logs its arguments and answers from the environment:
#
#   PROOF_<id>   exit codes, one per attempt; the last one repeats
#   PROOF_SLEEP  seconds each `dotnet` proof takes
#   PROBE_<id>   `published`, `absent`, or an exit code
#   PUSH         the status curl reports, or `fail` for no answer
#   AGE          the release's age in hours, or `fail` when gh cannot say
#   RELEASES     the file `gh release list` prints; unset, gh fails
#
# It runs under dash where there is one, as on the runner, so a bash-only line
# fails here first.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
shell="$(command -v dash || command -v sh)"
young=v0.3.0-alpha.10
stable=v0.3.0

write_stubs() {
  mkdir -p "$tmp/bin" "$tmp/release"
  cp "$here/prove-nuget.sh" "$tmp/prove-nuget.sh"
  cat > "$tmp/prove-install.sh" <<'EOF'
#!/bin/sh
echo "$*" >> "$LOG/proofs"
[ "$1" != dotnet ] || sleep "${PROOF_SLEEP:-0}"
eval "codes=\${PROOF_$1:-0}"
turn=$(grep -c "^$1 $2 " "$LOG/proofs")
for code in $codes; do
  turn=$((turn - 1))
  [ "$turn" -gt 0 ] || break
done
exit "$code"
EOF
  cat > "$tmp/probe.sh" <<'EOF'
#!/bin/sh
echo "$*" >> "$LOG/probes"
eval "answer=\${PROBE_$1:-absent}"
case "$answer" in published | absent) echo "$answer" ;; *) exit "$answer" ;; esac
EOF
  cat > "$tmp/bin/curl" <<'EOF'
#!/bin/sh
echo "$*" >> "$LOG/pushes"
cat >> "$LOG/push-stdin"
[ "$PUSH" != fail ] || { printf 000; exit 28; }
printf '%s' "$PUSH"
EOF
  cat > "$tmp/bin/gh" <<'EOF'
#!/bin/sh
echo "$*" >> "$LOG/gh"
case "$2" in
  view) [ "$AGE" != fail ] || exit 1
        jq -nc --argjson h "$AGE" '{publishedAt: (now - $h * 3600 | floor | todate)}' ;;
  list) [ -n "${RELEASES:-}" ] || exit 1; cat "$RELEASES" ;;
esac
EOF
  chmod +x "$tmp/bin/curl" "$tmp/bin/gh"
}

# run <prove-nuget.sh arguments>: its exit code in $code, its output in $tmp/out,
# and the stubs' logs emptied first. Settings go before it, as `PUSH=409 run …`.
run() {
  rm -rf "$tmp/log" "$tmp/summary"
  mkdir -p "$tmp/log"
  : > "$tmp/log/proofs"; : > "$tmp/log/pushes"; : > "$tmp/log/probes"
  code=0
  env PATH="$tmp/bin:$PATH" LOG="$tmp/log" GITHUB_STEP_SUMMARY="$tmp/summary" \
    NUGET_API_KEY="${KEY-s3cret-key}" PUSH="${PUSH:-409}" AGE="${AGE:-1}" RELEASES="${RELEASES:-}" \
    PROOF_SLEEP="${PROOF_SLEEP:-0}" PROOF_dotnet="${PROOF_dotnet:-0}" PROOF_dotnetserver="${PROOF_dotnetserver:-0}" \
    PROBE_dotnet="${PROBE_dotnet:-absent}" PROBE_dotnetserver="${PROBE_dotnetserver:-absent}" \
    "$shell" "$tmp/prove-nuget.sh" "$@" > "$tmp/out" 2>&1 || code=$?
}

gate() { run gate "$1" "$tmp/release" --deadline 0s; }

die() { cat "$tmp/out"; echo "FAIL: $*"; exit 1; }
exits() { [ "$code" = "$1" ] || die "$2 exited $code, not $1"; }
says() { grep -qF -- "$1" "$tmp/out" || die "$2 does not say '$1'"; }
silent() { ! grep -qF -- "$1" "$tmp/out" || die "$2 says '$1'"; }
lines() { [ "$(wc -l < "$tmp/log/$1" | tr -d ' ')" = "$2" ] || { cat "$tmp/log/$1"; die "$3: $1 has not $2 line(s)"; }; }

# 23.12.26c AC1
# absent and a 409: a pre-release at 23 hours passes with a warning and a
# summary line; at 24 hours, on a stable tag, or with no readable age it fails.
test_a_409_passes_only_a_young_pre_release() {
  PROOF_dotnet=1 AGE=23 gate "$young"
  exits 0 "a 23-hour pre-release"
  says "::warning::NuGet has accepted Lingara.Embed 0.3.0-alpha.10 " "a 23-hour pre-release"
  grep -qF "Lingara.Embed 0.3.0-alpha.10" "$tmp/summary" || die "the step summary does not name the package"
  grep -qF "nuget-recheck.yml" "$tmp/summary" || die "the step summary does not name the recheck"

  PROOF_dotnet=1 AGE=24 gate "$young"
  exits 1 "a 24-hour pre-release"
  says "Lingara.Embed 0.3.0-alpha.10: accepted, still validating" "a 24-hour pre-release"
  silent "::warning::" "a 24-hour pre-release"

  PROOF_dotnetserver=1 AGE=1 gate "$stable"
  exits 1 "a stable release"
  says "Lingara.Embed.Server 0.3.0: accepted, still validating" "a stable release"
  silent "::warning::" "a stable release"

  PROOF_dotnet=1 AGE=fail gate "$young"
  exits 1 "a pre-release of unknown age"
  says "the age of release $young cannot be read" "a pre-release of unknown age"
  silent "::warning::" "a pre-release of unknown age"
}

# 23.12.26c AC2
# On a pre-release, any status but 409 fails: 201 and 202 say the package was
# pushed again, the others name the status.
test_any_answer_but_409_fails() {
  local status
  for status in 201 202; do
    PROOF_dotnet=1 PUSH=$status gate "$young"
    exits 1 "a $status"
    says "NuGet had no good copy; pushed again, re-run this job" "a $status"
  done
  PROOF_dotnet=1 PUSH=403 gate "$young"
  exits 1 "a 403"
  says "a second push got: 403" "a 403"
  PROOF_dotnet=1 PUSH=fail gate "$young"
  exits 1 "no answer"
  says "a second push got: no answer" "no answer"
}

# 23.12.26c AC3
# A package the registry serves gets one last proof and never a push. A probe
# or a proof that breaks fails its package by name, with nothing pushed.
test_a_served_package_is_never_pushed_again() {
  PROOF_dotnet=1 PROBE_dotnet=published gate "$young"
  exits 1 "served but not installing"
  says "Lingara.Embed 0.3.0-alpha.10: served, but does not install; re-run this job" "served but not installing"
  lines pushes 0 "served but not installing"

  PROOF_dotnet="1 0" PROBE_dotnet=published gate "$young"
  exits 0 "installing on the last proof"
  [ "$(grep "^dotnet " "$tmp/log/proofs" | tail -n 1)" = "dotnet $young --deadline 0s" ] || die "the last proof is not one attempt"
  lines pushes 0 "installing on the last proof"

  PROOF_dotnet=1 PROBE_dotnet=7 gate "$young"
  exits 1 "a broken probe"
  says "Lingara.Embed 0.3.0-alpha.10: probe.sh exited 7" "a broken probe"
  lines pushes 0 "a broken probe"

  PROOF_dotnet=2 gate "$young"
  exits 1 "a broken proof"
  says "Lingara.Embed 0.3.0-alpha.10: the install proof itself failed (prove-install.sh exited 2)" "a broken proof"
  lines probes 0 "a broken proof"
  lines pushes 0 "a broken proof"
}

# 23.12.26c AC4
# dotnetserver gets what dotnet left of the deadline, down to one attempt, and
# a first failure does not stop the second package being graded.
test_both_packages_share_one_deadline() {
  PROOF_SLEEP=2 PROOF_dotnet=1 PROOF_dotnetserver=1 PUSH=403 run gate "$young" "$tmp/release" --deadline 2s
  exits 1 "both failing"
  grep -qx "dotnet $young --deadline 2s" "$tmp/log/proofs" || die "dotnet did not get the whole deadline"
  grep -qx "dotnetserver $young --deadline 0s" "$tmp/log/proofs" || die "dotnetserver did not get one attempt"
  says "Lingara.Embed 0.3.0-alpha.10: absent" "both failing"
  says "Lingara.Embed.Server 0.3.0-alpha.10: absent" "both failing"

  run gate "$young" "$tmp/release"
  exits 0 "both installing"
  grep -qx "dotnet $young --deadline 1800s" "$tmp/log/proofs" || die "the default deadline is not 30 minutes"
}

# 23.12.26c AC5
# The second push sends the release's own file with the protocol header, and
# the key reaches curl on stdin only. No key and no file are named failures.
test_the_key_is_never_an_argument() {
  PROOF_dotnet=1 gate "$young"
  lines pushes 1 "one absent package"
  grep -qF -- "-X PUT" "$tmp/log/pushes" || die "the push is not a PUT"
  grep -qF -- "package=@$tmp/release/lingara-embed-dotnet-$young.nupkg" "$tmp/log/pushes" || die "the push does not send the release's file"
  grep -qF -- "X-NuGet-Protocol-Version: 4.1.0" "$tmp/log/pushes" || die "the push has no protocol header"
  grep -qF -- "https://www.nuget.org/api/v2/package" "$tmp/log/pushes" || die "the push goes elsewhere"
  ! grep -qF "s3cret-key" "$tmp/log/pushes" || die "the key is one of curl's arguments"
  grep -qx "X-NuGet-ApiKey: s3cret-key" "$tmp/log/push-stdin" || die "the key is not on curl's stdin"
  silent "s3cret-key" "the log"

  KEY="" PROOF_dotnet=1 gate "$young"
  exits 1 "no key"
  says "NUGET_API_KEY is not set" "no key"
  lines pushes 0 "no key"

  PROOF_dotnet=1 run gate "$young" "$tmp/nowhere" --deadline 0s
  exits 1 "no file"
  says "there is no $tmp/nowhere/lingara-embed-dotnet-$young.nupkg" "no file"
  lines pushes 0 "no file"
}

# 23.12.26c AC6
# `due` prints the published releases under 48 hours old with their ages, an
# empty line for none, and fails when gh does.
test_due_lists_the_last_two_days() {
  jq -nc 'def at($h): now - $h * 3600 | floor | todate;
    [{tagName: "v4", isDraft: true, publishedAt: null}, {tagName: "v3", isDraft: false, publishedAt: at(0)},
     {tagName: "v2", isDraft: false, publishedAt: at(47)}, {tagName: "v1", isDraft: false, publishedAt: at(48)}]' > "$tmp/list.json"
  RELEASES="$tmp/list.json" run due
  exits 0 "due"
  [ "$(cat "$tmp/out")" = "v3=0 v2=47" ] || die "due does not list v3 and v2 alone"

  echo '[]' > "$tmp/list.json"
  RELEASES="$tmp/list.json" run due
  exits 0 "due with no release"
  [ "$(wc -l < "$tmp/out" | tr -d ' ')" = 1 ] && [ -z "$(cat "$tmp/out")" ] || die "due with no release is not one empty line"

  RELEASES="" run due
  exits 1 "due when gh fails"
}

# 23.12.26c AC7
# A package that does not install is a notice at 23 hours and red at 24, and one
# red release does not stop the next. A proof that breaks is red at any age.
test_a_day_old_release_must_install() {
  PROOF_dotnet=1 run recheck "$young=23"
  exits 0 "a 23-hour release"
  says "::notice::Lingara.Embed 0.3.0-alpha.10 " "a 23-hour release"

  PROOF_dotnet=1 run recheck "$young=24"
  exits 1 "a 24-hour release"
  says "Lingara.Embed 0.3.0-alpha.10 does not install" "a 24-hour release"
  says "re-run the publish-nuget job of the $young release run" "a 24-hour release"

  PROOF_dotnet=2 run recheck "$young=1"
  exits 1 "a broken proof at 1 hour"

  PROOF_dotnet=1 run recheck "$young=30" "$stable=30"
  exits 1 "two releases"
  lines proofs 4 "two releases"
  grep -qx "dotnetserver $stable --deadline 0s" "$tmp/log/proofs" || die "the second release was not proved"

  run recheck "$young"
  exits 2 "a release with no age"
}

# 23.12.26c AC8
# release.yml proves NuGet only through the gate, and the recheck is guarded,
# scheduled, and finds gh's token and release-manifest.
test_the_workflows_call_it() {
  local release="$root/.github/workflows/release.yml" recheck="$root/.github/workflows/nuget-recheck.yml" want
  : > "$tmp/out"
  [ "$(grep -cF 'prove-nuget.sh gate "$TAG" "$RUNNER_TEMP/release"' "$release")" = 1 ] || die "release.yml does not call the gate once"
  ! grep -q 'prove-install.sh dotnet' "$release" || die "release.yml still proves NuGet by itself"
  for want in "if: github.repository == 'Spinning-Cat-Studios/lingara_embeddable_sdk'" "- cron: '17 5,17 * * *'" \
    'GH_TOKEN: ${{ github.token }}' '"$RUNNER_TEMP/rm/bin" >> "$GITHUB_PATH"' 'prove-nuget.sh due' 'prove-nuget.sh recheck $DUE'; do
    grep -qF -- "$want" "$recheck" || die "nuget-recheck.yml has no: $want"
  done
}

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
write_stubs
for id in dotnet dotnetserver; do
  for tag in "$young" "$stable"; do echo bytes > "$tmp/release/lingara-embed-$id-$tag.nupkg"; done
done

for t in test_a_409_passes_only_a_young_pre_release test_any_answer_but_409_fails \
  test_a_served_package_is_never_pushed_again test_both_packages_share_one_deadline \
  test_the_key_is_never_an_argument test_due_lists_the_last_two_days \
  test_a_day_old_release_must_install test_the_workflows_call_it; do
  "$t"
  echo "✓ prove_nuget_test.sh: $t"
done
