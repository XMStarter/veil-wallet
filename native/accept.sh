#!/usr/bin/env bash
# The acceptance run on the owner's machine, in one command. It does, one
# after the other, and each only when the one before it has passed:
#
#   1. takes the latest commits of the branch that is checked out
#   2. builds the wallet library again if it is not built from the
#      patches of those commits                   (./check.sh library)
#   3. runs the checks as Linux programs          (./check.sh LEVELS)
#
#   ./accept.sh                       the levels offline and regtest
#   ./accept.sh offline regtest tor   the levels named
#   ./accept.sh --no-pull ...         leaves the commits as they are
#
# The levels are those of check.sh. At the end, and wherever the run
# stops, it names the logs to send and says how long the run took; the
# logs say how long each step did. The app itself is accepted on a phone,
# from a package built for Android; this run starts no app.
#
# The app for the desktop is no longer developed (docs/concept.md,
# "Decided after the first release"), and two steps this run used to take
# every time went with it. They are still here for whoever asks:
#
#   ./accept.sh --windows ...   then runs the same checks as Windows
#                               programs (./check.sh --windows LEVELS;
#                               `bridges` has no Windows form and is left
#                               out)
#   ./accept.sh --app ...       builds the app for Linux after the checks
#                               (./check.sh LEVELS app) and starts it
#
# For the owner's machine, inside WSL. It starts a Monero daemon and, with
# the levels that say so, connects to Tor: never for hosted CI, and never
# for a cloud session. check.sh refuses those levels in hosted CI itself.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
cd "$here"

# The whole run is this one function, called on the last line: the shell
# has then read all of the file before it runs any of it, and step 1 may
# replace the file underneath.
main() {
  local pull=1 app=0 windows=0 pulled=0
  local levels=()
  for word in "$@"; do
    case "$word" in
      --no-pull) pull=0 ;;
      --windows) windows=1 ;;
      --app) app=1 ;;
      # What the run does without being told, since the desktop was put
      # aside; taken so that a command written before then still works.
      --no-app) app=0 ;;
      # Given by this script to itself, once it has taken new commits.
      --pulled) pulled=1 ;;
      -h | --help | help)
        # The comment at the top of this file, as far as it goes.
        awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
        exit 0
        ;;
      -*)
        echo "error: unknown option '$word'" >&2
        exit 2
        ;;
      *) levels+=("$word") ;;
    esac
  done
  if [ "${#levels[@]}" = 0 ]; then levels=(offline regtest); fi

  local logs=()

  if [ "$pull" = 1 ] && [ "$pulled" = 0 ]; then
    step "the latest commits"
    if ! git pull --ff-only; then
      stopped "the latest commits could not be taken; nothing was run"
    fi
    # The commits may have brought a newer version of this script: the
    # rest of the run is that version's.
    local again=(--pulled)
    if [ "$windows" = 1 ]; then again+=(--windows); fi
    if [ "$app" = 1 ]; then again+=(--app); fi
    exec "$here/accept.sh" "${again[@]}" "${levels[@]}"
  fi
  echo
  echo "commit: $(git log -1 --format='%h %s')"

  # A library built from the patches before these commits would keep the
  # levels that need it from running at all.
  step "the wallet library, built again if it is not built from these patches"
  local before
  before="$(newest_log)"
  ./check.sh library
  local status=$?
  add_log "$before"
  if [ "$status" != 0 ]; then
    stopped "the wallet library could not be built"
  fi

  local for_linux=("${levels[@]}")
  if [ "$app" = 1 ]; then for_linux+=(app); fi
  step "the checks as Linux programs (${for_linux[*]})"
  before="$(newest_log)"
  ./check.sh "${for_linux[@]}"
  status=$?
  add_log "$before"
  if [ "$status" != 0 ]; then
    stopped "the checks failed as Linux programs"
  fi

  if [ "$windows" = 1 ]; then
    local for_windows=()
    for level in "${levels[@]}"; do
      if [ "$level" != bridges ]; then for_windows+=("$level"); fi
    done
    if [ "${#for_windows[@]}" = 0 ]; then
      step "nothing to run as Windows programs"
    else
      step "the checks as Windows programs (${for_windows[*]})"
      before="$(newest_log)"
      ./check.sh --windows "${for_windows[@]}"
      status=$?
      add_log "$before"
      if [ "$status" != 0 ]; then
        stopped "the checks failed as Windows programs"
      fi
    fi
  fi

  step "the checks passed"
  say_logs

  if [ "$app" = 0 ]; then exit 0; fi
  local built="$here/../app/build/linux/x64/release/bundle/veil"
  if [ ! -x "$built" ]; then
    echo
    echo "The app is not started: it was not built ($built is not there)."
    exit 0
  fi
  step "the app for Linux (close its window to end the run)"
  "$built"
}

step() {
  echo
  echo "=================================================================="
  echo "  $1"
  echo "=================================================================="
}

# The log check.sh wrote last.
newest_log() {
  # shellcheck disable=SC2012  # the names are check.sh's own: no spaces
  ls -t "$here"/target/check-logs/*.log 2>/dev/null | head -n 1
}

# Notes the log of the check that has just run, if it wrote one: a check
# that refuses to start writes none, and the newest log is then still the
# one from before, given here.
add_log() {
  local newest
  newest="$(newest_log)"
  if [ -n "$newest" ] && [ "$newest" != "$1" ]; then logs+=("$newest"); fi
}

say_logs() {
  echo
  # From where this script last started: after new commits, that is
  # once they were taken.
  if [ "$SECONDS" -ge 60 ]; then
    echo "the run took $((SECONDS / 60)) min $((SECONDS % 60)) s"
  else
    echo "the run took $SECONDS s"
  fi
  if [ "${#logs[@]}" = 0 ]; then return; fi
  echo "logs to send:"
  local log
  for log in "${logs[@]}"; do
    if [ -n "$log" ]; then echo "  $log"; fi
  done
}

# Ends the run where it is, saying why and which logs there are.
stopped() {
  step "stopped: $1"
  say_logs
  exit 1
}

main "$@"; exit $?
