#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p src
cat sources.txt local/sources.txt 2>/dev/null | grep -vE '^\s*(#|$)' | while IFS='|' read -r name source commit; do
    name=$(echo "$name" | xargs) source=$(echo "$source" | xargs) commit=$(echo "$commit" | xargs)
    [[ "$source" == https://* ]] || continue
    dir="src/$name"
    if [[ -d "$dir/.git" ]] && [[ "$(git -C "$dir" rev-parse HEAD)" == "$commit" ]]; then
        continue
    fi
    rm -rf "$dir"
    git init -q "$dir"
    git -C "$dir" fetch -q --depth 1 "$source" "$commit"
    git -C "$dir" -c advice.detachedHead=false checkout -q FETCH_HEAD
    echo "$name $(git -C "$dir" rev-parse --short HEAD)"
done

grep -vE '^\s*(#|$)' pairs.txt | while IFS='|' read -r name source commit _; do
    name=$(echo "$name" | xargs) source=$(echo "$source" | xargs) commit=$(echo "$commit" | xargs)
    dir="src/pairs/$name-${commit:0:7}"
    [[ -d "$dir/after" ]] && continue
    rm -rf "$dir"
    git init -q "$dir/git"
    git -C "$dir/git" fetch -q --depth 2 "$source" "$commit"
    for state in before after; do
        rev=$commit
        [[ $state == before ]] && rev="$commit^"
        mkdir -p "$dir/tmp/$name"
        git -C "$dir/git" archive "$rev" | tar -x -C "$dir/tmp/$name"
        mv "$dir/tmp" "$dir/$state"
    done
    rm -rf "$dir/git"
    echo "$name ${commit:0:7} before and after"
done
