#!/bin/bash
# deploy/install-essentials.sh
# Installation and updates on hyperdata. Run from the uploaded release directory.
set -euo pipefail
cd "$(dirname "$0")"
site=/etc/nginx/sites-available/strandz.it.conf
snippet=/etc/nginx/snippets/jig-essentials.conf
dest=/var/www/jig-essentials
test "$(id -u)" = 0
test -s jig-essentials/index.html
test -s jig-essentials/plugins/jigbass/profile.ttl
test -z "$(find jig-essentials -type l -print -quit)"
updating=false
if grep -Fxq "include $snippet;" "$site"; then
    test -d "$dest" && test -f "$snippet" || exit 1
    updating=true
else
    anchor='include /etc/nginx/snippets/jiggy.conf;'
    if ! grep -Fxq "$anchor" "$site"; then
        anchor='include /home/github/jigdaw/deploy/nginx/jigdaw.conf;'
    fi
    test "$(grep -Fxc "$anchor" "$site")" = 1
    for path in "$dest" "$snippet"; do
        if test -e "$path" || test -L "$path"; then echo "Already exists $path" >&2; exit 1; fi
    done
fi
nginx -t
backup=$(mktemp -d /var/backups/jig-essentials.XXXXXXXX)
cp -p "$site" "$backup/site.conf"
echo "Backup in $backup"
stage=$(mktemp -d /var/www/.essentials.XXXXXXXX)
cp -R jig-essentials "$stage/site"
chmod -R u=rwX,go=rX "$stage/site"
if $updating; then
    cp -p "$snippet" "$backup/previous.conf"
    mv "$dest" "$stage/previous"
fi
rollback() {
    cp -p "$backup/site.conf" "$site"
    if test -e "$snippet"; then mv "$snippet" "$backup/"; fi
    if test -d "$dest"; then mv "$dest" "$backup/"; fi
    if $updating; then
        mv "$stage/previous" "$dest"
        cp -p "$backup/previous.conf" "$snippet"
    fi
    nginx -t && systemctl reload nginx
}
trap rollback ERR
mv "$stage/site" "$dest"
install -m 644 jig-essentials.conf "$snippet"
if ! $updating; then
    awk -v anchor="$anchor" -v snippet_line="include $snippet;" '
        $0 == anchor { print; print snippet_line; next }
        { print }
    ' "$backup/site.conf" > "$backup/updated.conf"
    cat "$backup/updated.conf" > "$site"
fi
grep -Fxq "include $snippet;" "$site"
nginx -t
systemctl reload nginx
sleep 1
base=https://strandz.it/jig-essentials
curl -fsS "$base/" | cmp - "$dest/index.html"
for pair in text/html:index.html text/turtle:profile.ttl application/ld+json:profile.jsonld; do
    curl -fsS -H "Accept: ${pair%:*}" "$base/plugins/jigbass/" | cmp - "$dest/plugins/jigbass/${pair#*:}"
done
trap - ERR
if $updating; then mv "$stage/previous" "$backup/previous"; fi
rmdir "$stage"
echo "Published $base/"
