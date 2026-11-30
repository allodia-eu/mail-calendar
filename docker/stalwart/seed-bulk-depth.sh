# Sourced by seed.sh inside its bulk block (SEED_BULK=1): folders for the message list's paging
# and for the folder pane's older-mail notice (docs/folder-pane.md, rule 36). Uses seed.sh's
# `log`, `imap_cmd`, `imap_clear`, `ALICE` and `ALICE_PW`.
#
# Unlike the rest of the bulk seed, these are dated relative to the day of the seed: "recent" has
# to stay inside a new account's sync depth (three months) and "older" outside it, which no fixed
# date does for long.
#
#   Paging     250 messages over the last month: two and a half pages of 100, so the list grows
#              as it scrolls, more than once.
#   OlderMail  20 recent messages, 15 from about five months ago and 15 from about two years ago:
#              the notice at the end of a list that needs scrolling, and a press that finds mail.
#   FewOld     3 recent messages and 10 from eight to eleven months ago: the notice under a list
#              short enough to show it without scrolling, and a press that finds nothing.
#   OnlyOld    10 messages from a year ago or more: the empty state with the fetch action.
#
# ⚠️ Sync depth reads the date the server received a message (IMAP's INTERNALDATE, JMAP's
# `receivedAt`), not its Date header, and curl's APPEND cannot set it: every message would be
# received today. So these go through one IMAP session of our own, each APPEND carrying its date
# as a LITERAL+ literal (RFC 7888), which needs no wait for the server between commands.

DEPTH_SESSION=$(mktemp)

# Adds to the session one message for mailbox $1, numbered $2, received $3 days ago.
depth_message() { # mailbox  index  days-ago
  _day=$(LC_ALL=C date -u -d "-$3 days" '+%d %b %Y')
  _time=$(printf '%02d:%02d:00' $((8 + $2 % 12)) $(($2 * 7 % 60)))
  _f=$(mktemp)
  {
    printf 'From: carol@lists.test\r\n'
    printf 'To: alice@test.local\r\n'
    printf 'Subject: %s %03d (%s days ago)\r\n' "$1" "$2" "$3"
    printf 'Message-ID: <depth-%s-%s@test.local>\r\n' "$1" "$2"
    printf 'Date: %s, %s %s +0000\r\n' "$(LC_ALL=C date -u -d "-$3 days" '+%a')" "$_day" "$_time"
    printf 'Content-Type: text/plain; charset=utf-8\r\n\r\n'
    printf '%s fixture %s.\r\n' "$1" "$2"
  } >"$_f"
  printf 'd%s%s APPEND %s "%s %s +0000" {%s+}\r\n' "$1" "$2" "$1" \
    "$(echo "$_day" | tr ' ' '-')" "$_time" "$(wc -c <"$_f" | tr -d ' ')" >>"$DEPTH_SESSION"
  cat "$_f" >>"$DEPTH_SESSION"
  printf '\r\n' >>"$DEPTH_SESSION"
  rm -f "$_f"
}

# Adds messages $2 to $3 of mailbox $1, message i received `$4 + i * $5 / $6` days ago.
depth_run() { # mailbox  first  last  base-days  numerator  denominator
  _i=$2
  while [ "$_i" -le "$3" ]; do
    depth_message "$1" "$_i" $(($4 + _i * $5 / $6))
    _i=$((_i + 1))
  done
}

log "bulk seed: Paging, OlderMail, FewOld and OnlyOld, dated from today"
for mbox in Paging OlderMail FewOld OnlyOld; do
  imap_cmd INBOX "CREATE $mbox" >/dev/null 2>&1 || true
  imap_clear "$mbox"
done

printf 'dlogin LOGIN "%s" "%s"\r\n' "$ALICE" "$ALICE_PW" >"$DEPTH_SESSION"
depth_run Paging 1 250 1 1 8         # 1 to 32 days ago, eight a day
depth_run OlderMail 1 20 1 1 1       # 2 to 21 days
depth_run OlderMail 21 35 120 1 1    # 141 to 155 days: the first press, to six months, finds them
depth_run OlderMail 36 50 700 1 1    # 736 to 750 days: held back until "all mail"
depth_run FewOld 1 3 1 1 1           # 2 to 4 days
depth_run FewOld 4 13 200 10 1       # 240 to 330 days: nine months finds some, twelve the rest
depth_run OnlyOld 1 10 365 5 1       # 370 to 415 days
printf 'dlogout LOGOUT\r\n' >>"$DEPTH_SESSION"

# Each APPEND answers `d<mailbox><n> OK`; anything else is a fixture that did not land.
_appended=$(openssl s_client -quiet -connect 127.0.0.1:993 <"$DEPTH_SESSION" 2>/dev/null |
  grep -c '^d[A-Za-z]*[0-9][0-9]* OK')
rm -f "$DEPTH_SESSION"
[ "$_appended" -eq 323 ] || log "bulk seed: only $_appended of 323 dated messages were appended"
