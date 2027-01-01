# Sourced by the scripts beside it, which run in the worktree they are started from.
SCRIPTS=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
STATE=$HOME/.cache/rinx-work-issues
cd "$(git rev-parse --show-toplevel)" || exit 1
if [ "$(git rev-parse --path-format=absolute --git-dir)" = "$(git rev-parse --path-format=absolute --git-common-dir)" ]; then
  echo "this is the main checkout, which belongs to the user; run it in a worktree" >&2
  exit 2
fi

clean_tree() {
  [ -z "$(git status --porcelain)" ] || { echo "the tree is not clean:"; git status --short; return 1; }
}

# LAYERS: the unmerged branches of the stack checked out, bottom first. IN_STACK: empty if
# the branch checked out is in none.
# Ends the script if `gh-agent stack` cannot tell, which must not be taken for "no stack".
read_stack() {
  local json code
  LAYERS=() IN_STACK=''
  [ -n "$(git branch --show-current)" ] || return 0 # a detached HEAD is in no stack
  json=$(gh-agent stack view --json 2> /dev/null); code=$?
  case $code in
    0) IN_STACK=1; mapfile -t LAYERS < <(jq -r '.branches[] | select(.isMerged | not) | .name' <<< "$json") ;;
    2) ;;
    *) echo "gh-agent stack view failed (exit $code); try again"; exit 1 ;;
  esac
}

# Runs a command and prints its output only if it fails.
quietly() {
  local output
  output=$("$@" 2>&1) || { echo "$output"; return 1; }
}
