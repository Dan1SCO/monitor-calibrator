#!/bin/sh
# shellcheck disable=SC1003 # tr reads '\\' as one backslash: Windows paths come with them
# After Claude edits a file, run this project's commit checks (prek) on that file and send back what still fails.
#
# Claude Code runs this after every Edit or Write (.claude/settings.json). Formatters fix the file on the first run, so
# only problems left after a second run reach Claude (exit code 2). Whole-project type checks and tests are skipped
# here: the language servers report type errors as Claude edits, and the commit runs everything. Needs jq.

# hook ids too slow to run after every edit
SKIP="clippy,typecheck,test,pester"
export SKIP

path=$(jq -r '.tool_input.file_path // empty' 2>/dev/null | tr '\\' '/') || exit 0
root=$(printf '%s' "${CLAUDE_PROJECT_DIR:-$PWD}" | tr '\\' '/')
[ -n "$path" ] && [ -f "$path" ] && [ -f "$root/.pre-commit-config.yaml" ] || exit 0
command -v prek >/dev/null 2>&1 || exit 0
case $path in
"$root"/*) rel=${path#"$root"/} ;;
*) exit 0 ;; # a file outside the project
esac
checks() { (cd "$root" && prek run --color never --files "$rel" 2>&1); }
checks >/dev/null && exit 0
out=$(checks) && exit 0 # the first run may only have fixed the file
{
    echo "Checks still fail on $rel:"
    printf '%s\n' "$out" | grep -v -e 'Passed$' -e 'Skipped$' | tail -c 4000
} >&2
exit 2
