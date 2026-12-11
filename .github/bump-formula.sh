#!/bin/sh
# Points a Homebrew formula at a new release.
# usage: bump-formula.sh FORMULA VERSION SHA256SUMS
# Every url gets the new version; the sha256 line after it gets the sum of
# that url's file from SHA256SUMS. Fails if a file has no sum.
set -eu
formula=$1 version=$2 sums=$3

awk -v version="$version" -v sums="$sums" '
BEGIN {
    while ((getline line < sums) > 0) {
        split(line, f, /[ *]+/)
        sum[f[2]] = f[1]
    }
}
/^ *url "/ {
    sub(/\/download\/v[^\/]+\//, "/download/v" version "/")
    file = $0
    sub(/.*\//, "", file)
    sub(/".*/, "", file)
    if (!(file in sum)) { print "no sum for " file > "/dev/stderr"; exit 1 }
    print
    next
}
/^ *sha256 "/ && file != "" {
    sub(/"[0-9a-f]+"/, "\"" sum[file] "\"")
    file = ""
}
{ print }
' "$formula" > "$formula.new"
mv "$formula.new" "$formula"
