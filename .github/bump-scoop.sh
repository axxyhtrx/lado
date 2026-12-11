#!/bin/sh
# Points a Scoop manifest at a new release.
# usage: bump-scoop.sh MANIFEST VERSION SHA256SUMS
# Every architecture's url gets the new version and its hash the sum of
# that file from SHA256SUMS. Fails if a file has no sum.
set -eu
manifest=$1 version=$2 sums=$3

sums_json=$(awk '{ sub(/^\*/, "", $2); printf "%s\"%s\":\"%s\"", (NR > 1 ? "," : "{"), $2, $1 } END { print "}" }' "$sums")

jq --arg v "$version" --argjson sums "$sums_json" '
  .version = $v
  | .architecture |= with_entries(
      .value.url |= sub("/download/v[^/]+/"; "/download/v" + $v + "/")
      | .value.hash = ($sums[.value.url | split("/") | last]
          // error("no sum for " + (.value.url | split("/") | last)))
    )
' "$manifest" > "$manifest.new"
mv "$manifest.new" "$manifest"
