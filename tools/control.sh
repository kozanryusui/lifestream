#!/usr/bin/env bash
# Sends a command to the control channel of a running game and prints the
# response line. Usage: tools/control.sh <port> "<command>"
set -euo pipefail
if [ $# -ne 2 ]; then
    echo "usage: $0 <port> \"<command>\"" >&2
    exit 2
fi
exec 3<>"/dev/tcp/127.0.0.1/$1"
printf '%s\n' "$2" >&3
read -r line <&3
exec 3>&-
echo "$line"
case "$line" in
    ok*) ;;
    *) exit 1 ;;
esac
