#!/usr/bin/env bash
# Retry temporary repository throttling or network failures without hiding code/test errors.
set -uo pipefail
for attempt in 1 2 3 4; do
  log="$(mktemp)"
  gradle --no-daemon "$@" 2>&1 | tee "$log"
  result=${PIPESTATUS[0]}
  if [ "$result" -eq 0 ]; then rm -f "$log"; exit 0; fi
  if [ "$attempt" -eq 4 ] || ! grep -Eqi 'Received status code (429|502|503|504)|Too Many Requests|Read timed out|Connection reset|Connect timed out|Temporary failure in name resolution' "$log"; then
    rm -f "$log"
    exit "$result"
  fi
  rm -f "$log"
  echo "::warning::Temporary dependency download failure; retry $attempt of 3"
  sleep "$((attempt * 25))"
done
