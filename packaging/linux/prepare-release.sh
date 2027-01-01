#!/usr/bin/env bash
# Run only on the release branch after all matrix checks succeeded.
# API failures stop the job; never mutate a pre-existing release or tag.
set -euo pipefail
repo="${GITHUB_REPOSITORY:?GitHub repository}"
commit="${GITHUB_SHA:?GitHub commit}"
: "${GH_TOKEN:?GitHub token}"
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
tag="v$version"
current=$(gh api "repos/$repo/git/ref/heads/release" --jq .object.sha)
if [[ "$current" != "$commit" ]]; then
    echo "Release branch moved; skipping stale build."
    exit 0
fi
bash packaging/linux/release-assets.sh verify "$version" release
# Use authenticated, paginated REST queries. Unlike a failed tag lookup, a
# successful empty listing proves absence; a network/auth failure is fatal.
tags=$(gh api --paginate --slurp "repos/$repo/tags?per_page=100")
releases=$(gh api --paginate --slurp "repos/$repo/releases?per_page=100")
if ! jq -e 'type == "array" and length > 0 and all(.[]; type == "array" and all(.[]; (.name | type) == "string"))' <<<"$tags" >/dev/null; then
    echo "Invalid GitHub tag listing; refusing to create a draft." >&2
    exit 1
fi
# The web UI can save an unrelated draft with an explicitly null tag_name.
# Accept that documented case only for drafts; reject missing/malformed fields.
if ! jq -e 'type == "array" and length > 0 and all(.[]; type == "array" and all(.[]; type == "object" and has("tag_name") and ((.tag_name | type) == "string" or (.tag_name == null and .draft == true))))' <<<"$releases" >/dev/null; then
    echo "Invalid GitHub release listing; refusing to create a draft." >&2
    exit 1
fi
tag_count=$(jq --arg tag "$tag" '[.[][] | select(.name == $tag)] | length' <<<"$tags")
release_count=$(jq --arg tag "$tag" '[.[][] | select(.tag_name == $tag)] | length' <<<"$releases")
if [[ "$tag_count" != 0 || "$release_count" != 0 ]]; then
    echo "Release or tag $tag already exists; refusing to change it." >&2
    exit 1
fi
# The branch may have changed during artifact/API verification.
current=$(gh api "repos/$repo/git/ref/heads/release" --jq .object.sha)
[[ "$current" == "$commit" ]] || { echo "Release branch moved; skipping stale build."; exit 0; }
# Capture the new draft's numeric ID from the create response. Upload and edit
# that exact draft, never an eventually consistent lookup by its tag.
draft=$(gh api --method POST "repos/$repo/releases" -f tag_name="$tag" -f target_commitish="$commit" \
    -f name="INCOMPLETE - DrawCraft $version" -F draft=true -F generate_release_notes=true)
id=$(jq -er --arg tag "$tag" --arg commit "$commit" --arg title "INCOMPLETE - DrawCraft $version" \
    'select(.draft == true and .tag_name == $tag and .target_commitish == $commit and .name == $title) | .id | select(type == "number" and . > 0)' <<<"$draft")
# A failed upload leaves the new draft visibly incomplete. GitHub's upload
# endpoint is distinct from its REST API host; asset names are validated above.
for asset in release/drawcraft-* release/SHA256SUMS.txt; do
    name=$(basename "$asset")
    size=$(stat -c %s "$asset")
    response=$(curl --proto '=https' --fail-with-body --silent --show-error --request POST \
        -H "Authorization: Bearer $GH_TOKEN" -H 'Accept: application/vnd.github+json' \
        -H 'Content-Type: application/octet-stream' --data-binary "@$asset" \
        "https://uploads.github.com/repos/$repo/releases/$id/assets?name=$name")
    jq -e --arg name "$name" --argjson size "$size" \
        '.name == $name and .state == "uploaded" and .size == $size' <<<"$response" >/dev/null
done
# Do not finalize a stale or manually published draft. No automatic publication.
current=$(gh api "repos/$repo/git/ref/heads/release" --jq .object.sha)
[[ "$current" == "$commit" ]] || { echo "Release branch moved; draft remains INCOMPLETE." >&2; exit 1; }
draft=$(gh api "repos/$repo/releases/$id")
jq -e --argjson id "$id" --arg tag "$tag" --arg commit "$commit" \
    '.id == $id and .draft == true and .tag_name == $tag and .target_commitish == $commit' <<<"$draft" >/dev/null
gh api --method PATCH "repos/$repo/releases/$id" -f name="DrawCraft $version" --jq .html_url
