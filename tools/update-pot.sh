#!/bin/sh
# Regenerates po/hindsight-app.pot from the Rust sources named in po/POTFILES.in.
# POTFILES.in holds patterns of the form dir/**/name, because xgettext itself reads only literal file names.
# Keywords match src/i18n.rs: tr(msgid), ntr(singular, plural, n), ptr(context, msgid).
# xgettext --language=Rust exists from GNU gettext 0.24.
# Older versions (the devcontainer has 0.23.1) lack it, and --language=C reads the same call syntax, so it stands in.
# xtr is the last resort.
set -eu

cd "$(dirname "$0")/.."

list=$(mktemp)
trap 'rm -f "$list"' EXIT

while IFS= read -r pattern; do
    case "$pattern" in ''|'#'*) continue ;; esac
    find "${pattern%%/\*\*/*}" -type f -name "${pattern##*/}" | LC_ALL=C sort >> "$list"
done < po/POTFILES.in

keywords="--keyword=tr --keyword=ntr:1,2 --keyword=ptr:1c,2"

if command -v xgettext >/dev/null 2>&1; then
    if xgettext --language=Rust -o /dev/null /dev/null >/dev/null 2>&1; then
        language=Rust
    else
        language=C
    fi
    # shellcheck disable=SC2086
    xgettext --language="$language" --from-code=UTF-8 --force-po $keywords \
        --package-name=hindsight-app --add-comments=TRANSLATORS \
        --files-from="$list" --output=po/hindsight-app.pot
elif command -v xtr >/dev/null 2>&1; then
    # shellcheck disable=SC2046,SC2086
    xtr $keywords --output=po/hindsight-app.pot $(cat "$list")
else
    echo "update-pot: need xgettext or xtr" >&2
    exit 1
fi
