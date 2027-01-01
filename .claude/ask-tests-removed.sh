#!/bin/sh
# Claude Code runs this before each command. Those that get around the check for lost tests need the user's yes: docs/test-stand.md.
# A short `-n` is `--no-verify`. It may ask once too often, such as for a message with ` -n`.
if grep -qiE 'TESTS_REMOVED|--no-v|hooksPath|commit[^|;&]* -[a-z]*n|label.*tests.removed'; then
    echo '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"This gets around the check for lost tests. Agree only if each test named in the command should go."}}'
fi
