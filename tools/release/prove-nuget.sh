#!/bin/sh
# prove-nuget.sh — the NuGet verdict of a release (ADR 23.12.26c)
#
#   gate <tag> <dir of the release's .nupkg files> [--deadline <N>m|<N>s]
#   due                      one line: <tag>=<age in whole hours> …, empty when nothing is due
#   recheck <tag>=<hours> …  prove both packages of each, one attempt each
#
# NuGet shows no "validating" status: until validation ends, a package it has
# accepted answers 404, like one that was never pushed. So when the install
# proof runs out of time, `gate` pushes the same bytes again and reads the
# status. 409 means NuGet holds the version and has not failed its validation
# (it replaces one that failed). A pre-release under a day old then passes with
# a warning, and nuget-recheck.yml proves its install later through `due` and
# `recheck`. A stable release fails until it installs.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
push_url=https://www.nuget.org/api/v2/package
packages="dotnet dotnetserver"
# The gate warns only below this age, and the recheck goes red from it, so no
# warning is given that the recheck will not follow up.
grace_hours=24
due_hours=48
# jq computes ages because `date` parses differently on a Mac.
age_def='def age: [((now - (.publishedAt | fromdateiso8601)) / 3600 | floor), 0] | max;'

usage() {
    echo "usage: prove-nuget.sh gate <tag> <dir> [--deadline <N>m|<N>s] | due | recheck <tag>=<hours> …" >&2
    exit 2
}

fail() { echo "prove-nuget.sh: $*" >&2; return 1; }

is_number() { case "$1" in '' | *[!0-9]*) return 1 ;; esac; }

# The name a reader looks for on nuget.org, with its version.
package_name() {
    case "$1" in
        dotnet) echo "Lingara.Embed ${2#v}" ;;
        dotnetserver) echo "Lingara.Embed.Server ${2#v}" ;;
    esac
}

# 0: installs. 1: does not install. 2: the proof itself broke, already said.
# Only prove-install.sh's exit 1 is an answer about the package.
prove() {
    proof=0
    sh "$here/prove-install.sh" "$1" "$2" --deadline "$3" || proof=$?
    case "$proof" in
        0 | 1) return "$proof" ;;
        *) fail "$(package_name "$1" "$2"): the install proof itself failed (prove-install.sh exited $proof)" || return 2 ;;
    esac
}

# The release's age in whole hours. gh's JSON goes through a variable because
# sh has no pipefail.
release_age() {
    json=$(gh release view "$1" --json publishedAt) || return 1
    hours=$(printf '%s' "$json" | jq -r "$age_def age") || return 1
    is_number "$hours" && echo "$hours"
}

# Push the release's own file again and print the status, or `no answer`. The
# key goes to curl on stdin, so it is in no argument list.
push_again() {
    printf 'X-NuGet-ApiKey: %s\n' "$NUGET_API_KEY" |
        curl -s -o /dev/null -w '%{http_code}' --max-time 60 -X PUT \
            -H 'X-NuGet-Protocol-Version: 4.1.0' -H @- -F "package=@$1" "$push_url"
}

# NuGet answered 409: it holds the package and is still validating it.
grade_held() {
    name=$(package_name "$1" "$2")
    held="$name: accepted, still validating; re-run this job once it is listed"
    case "$2" in
        *-*) ;;
        *) fail "$held"; return 1 ;;
    esac
    age=$(release_age "$2") ||
        { fail "$name: accepted, still validating, and the age of release $2 cannot be read"; return 1; }
    [ "$age" -lt "$grace_hours" ] || { fail "$held (the release is $age hours old)"; return 1; }

    warning="NuGet has accepted $name but is still validating it, so it cannot be installed yet. nuget-recheck.yml will prove its install."
    echo "::warning::$warning"
    [ -z "${GITHUB_STEP_SUMMARY:-}" ] || echo "$warning" >> "$GITHUB_STEP_SUMMARY"
}

grade_absent() {
    name=$(package_name "$1" "$2")
    file="$3/lingara-embed-$1-$2.nupkg"
    [ -n "${NUGET_API_KEY:-}" ] || { fail "$name: absent, and NUGET_API_KEY is not set"; return 1; }
    [ -f "$file" ] || { fail "$name: absent, and there is no $file"; return 1; }

    status=$(push_again "$file") || status="no answer"
    case "$status" in
        409) grade_held "$1" "$2" ;;
        201 | 202) fail "$name: NuGet had no good copy; pushed again, re-run this job" ;;
        *) fail "$name: absent, and a second push got: $status" ;;
    esac
}

# One package, start to verdict: grade <id> <tag> <dir> <seconds left>.
grade() {
    code=0
    prove "$1" "$2" "${4}s" || code=$?
    [ "$code" = 1 ] || return "$code"

    name=$(package_name "$1" "$2")
    code=0
    state=$(sh "$here/probe.sh" "$1" "$2") || code=$?
    [ "$code" = 0 ] || { fail "$name: probe.sh exited $code"; return 1; }
    case "$state" in
        # It may have appeared between the last attempt and the probe.
        published)
            prove "$1" "$2" 0s || code=$?
            [ "$code" != 1 ] || fail "$name: served, but does not install; re-run this job"
            return "$code" ;;
        absent) grade_absent "$1" "$2" "$3" ;;
        *) fail "$name: probe.sh answered '$state'" ;;
    esac
}

gate() {
    [ $# -ge 2 ] || usage
    tag=$1 dir=$2 deadline=30m
    shift 2
    if [ $# -gt 0 ]; then
        [ $# = 2 ] && [ "$1" = --deadline ] || usage
        deadline=$2
    fi
    is_number "${deadline%[ms]}" || usage
    case "$deadline" in
        *m) seconds=$(( ${deadline%m} * 60 )) ;;
        *s) seconds=${deadline%s} ;;
        *) usage ;;
    esac

    # One deadline for both: they were pushed within a second of each other, so
    # waiting for the first is also waiting for the second.
    end=$(( $(date +%s) + seconds ))
    failed=0
    for id in $packages; do
        left=$(( end - $(date +%s) ))
        [ "$left" -ge 0 ] || left=0
        grade "$id" "$tag" "$dir" "$left" || failed=1
    done
    return "$failed"
}

due() {
    json=$(gh release list --json tagName,isDraft,publishedAt) || { fail "gh release list failed"; return 1; }
    printf '%s' "$json" | jq -r --argjson limit "$due_hours" "$age_def"'
        [.[] | select(.isDraft | not) | {tagName, age: age} | select(.age < $limit) | "\(.tagName)=\(.age)"] | join(" ")' ||
        { fail "gh release list gave JSON that cannot be read"; return 1; }
}

# recheck_package <id> <tag> <hours>
recheck_package() {
    code=0
    prove "$1" "$2" 0s || code=$?
    [ "$code" = 1 ] || return "$code"
    name=$(package_name "$1" "$2")
    if [ "$3" -lt "$grace_hours" ]; then
        echo "::notice::$name does not install yet; its release is $3 hours old, and this fails from $grace_hours"
        return 0
    fi
    fail "$name does not install $3 hours after its release; re-run the publish-nuget job of the $2 release run"
}

recheck() {
    [ $# -ge 1 ] || usage
    for release in "$@"; do
        case "$release" in ?*=*) is_number "${release##*=}" || usage ;; *) usage ;; esac
    done
    failed=0
    for release in "$@"; do
        for id in $packages; do
            recheck_package "$id" "${release%=*}" "${release##*=}" || failed=1
        done
    done
    return "$failed"
}

[ $# -ge 1 ] || usage
mode=$1
shift
case "$mode" in
    gate) gate "$@" ;;
    due) [ $# = 0 ] || usage; due ;;
    recheck) recheck "$@" ;;
    *) usage ;;
esac
