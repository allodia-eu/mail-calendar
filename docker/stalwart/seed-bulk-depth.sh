# Sourced by seed.sh inside its bulk block (SEED_BULK=1): folders for the message list's paging
# and for the folder pane's older-mail notice (docs/folder-pane.md, rule 36). Uses seed.sh's
# `log`, `imap_cmd`, `imap_clear` and `imap_append`.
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

# Appends one message to $1, sent $3 days ago, numbered $2 within the folder.
depth_message() { # mailbox  index  days-ago
  _when=$(LC_ALL=C date -u -d "-$3 days" '+%a, %d %b %Y')
  _f=$(mktemp)
  {
    printf 'From: carol@lists.test\n'
    printf 'To: alice@test.local\n'
    printf 'Subject: %s %03d (%s days ago)\n' "$1" "$2" "$3"
    printf 'Message-ID: <depth-%s-%s@test.local>\n' "$1" "$2"
    printf 'Date: %s %02d:%02d:00 +0000\n' "$_when" $((8 + $2 % 12)) $(($2 * 7 % 60))
    printf 'Content-Type: text/plain; charset=utf-8\n\n'
    printf '%s fixture %s.\n' "$1" "$2"
  } >"$_f"
  imap_append "$_f" "$1" || true
  rm -f "$_f"
}

# Appends messages $2 to $3 of mailbox $1, message i sent `$4 + i * $5 / $6` days ago.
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

depth_run Paging 1 250 1 1 8         # 1 to 32 days ago, eight a day
depth_run OlderMail 1 20 1 1 1       # 2 to 21 days
depth_run OlderMail 21 35 120 1 1    # 141 to 155 days: the first press, to six months, finds them
depth_run OlderMail 36 50 700 1 1    # 736 to 750 days: held back until "all mail"
depth_run FewOld 1 3 1 1 1           # 2 to 4 days
depth_run FewOld 4 13 200 10 1       # 240 to 330 days: nine months finds some, twelve the rest
depth_run OnlyOld 1 10 365 5 1       # 370 to 415 days
