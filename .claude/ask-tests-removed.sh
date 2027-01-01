#!/bin/sh
# Claude Code runs this before each command. Those that get around the check for lost tests need the user's yes: docs/test-stand.md.
input=$(cat)
# With real line ends and without quoted text, as a commit message can hold anything.
bare=$(printf '%s' "$input" | awk '{ gsub(/\\n/, "\n"); gsub(/\\"([^"\\]|\\[^"])*\\"/, "Q"); gsub(/\047[^\047]*\047/, "Q"); print }')
# `git commit -n` is `--no-verify`. Only reading the setting or the variable is fine.
if printf '%s' "$input" | grep -qiE 'TESTS_REMOVED *=|--no-v|hooksPath[= ]+[^ |;&>]|unset[^|;&]*hooksPath|label.*tests.{1,3}removed' ||
    printf '%s' "$bare" | grep -qE 'git( -[^ ]+( [^- ][^ ]*)?)* commit( [^|;&"]*)? -[a-zA-Z]*n'; then
    echo '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"This gets around the check for lost tests. Agree only if each test named in the command should go."}}'
fi
