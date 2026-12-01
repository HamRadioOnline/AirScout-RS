#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

if [[ $# != 1 ]]; then
    echo 'Usage: check-tag.sh <tag>' >&2
    exit 2
fi

tag=$1
# Display version U1.U2.U3.U4.PPP: no leading zeros in U1-U4, U4 <= 999, PPP is 001-999.
display='(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]{0,2})\.(00[1-9]|0[1-9][0-9]|[1-9][0-9]{2})'
if [[ "$tag" =~ ^v($display)$ ]]; then
    version=${BASH_REMATCH[1]}
    channel=stable
    prerelease=false
elif [[ "$tag" =~ ^(alpha|beta)-v($display)-[A-Za-z0-9.]+$ ]]; then
    version=${BASH_REMATCH[2]}
    channel=${BASH_REMATCH[1]}
    prerelease=true
else
    echo "::error::Tag '$tag' is neither v<version> nor alpha-/beta-v<version>-<suffix> with a display version U1.U2.U3.U4.PPP" >&2
    exit 1
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
display_version=$(sed -n '/^\[workspace.metadata.airscout\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml")
if [[ ! "$display_version" =~ ^$display$ ]]; then
    echo "::error::Cargo.toml [workspace.metadata.airscout] version '$display_version' is not a display version U1.U2.U3.U4.PPP" >&2
    exit 1
fi
if [[ "$version" != "$display_version" ]]; then
    echo "::error::Tag version $version differs from the Cargo.toml display version $display_version" >&2
    exit 1
fi
[[ "$display_version" =~ ^$display$ ]]
cargo_expected="${BASH_REMATCH[1]}.${BASH_REMATCH[2]}.$((10#${BASH_REMATCH[3]} * 1000000 + 10#${BASH_REMATCH[4]} * 1000 + 10#${BASH_REMATCH[5]}))"
workspace_version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml")
if [[ "$workspace_version" != "$cargo_expected" ]]; then
    echo "::error::Cargo.toml version $workspace_version is not the Cargo form $cargo_expected of display version $display_version" >&2
    exit 1
fi

# GHCR uses the stable version as an immutable tag and the full beta release tag
# as a version annotation for precedence. Check these forms before building.
canonical_version="^$display\$"
if [[ "$channel" != alpha && ( ! "$version" =~ $canonical_version || ${#version} -gt 128 ) ]]; then
    echo "::error::Version '$version' must be a display version U1.U2.U3.U4.PPP of at most 128 characters for GHCR" >&2
    exit 1
fi
if [[ "$channel" == beta ]]; then
    suffix=${tag#beta-v"$version"-}
    identifiers='^[A-Za-z0-9]+(\.[A-Za-z0-9]+)*$'
    leading_zero='(^|\.)0[0-9]+(\.|$)'
    if [[ ${#tag} -gt 128 || ! "$suffix" =~ $identifiers || "$suffix" =~ $leading_zero ]]; then
        echo "::error::Beta tags must be at most 128 characters with dot-separated alphanumeric identifiers and no leading zeros in numeric identifiers" >&2
        exit 1
    fi
fi

printf 'tag=%s\nversion=%s\nchannel=%s\nprerelease=%s\n' \
    "$tag" "$version" "$channel" "$prerelease" >> "${GITHUB_OUTPUT:?Set GITHUB_OUTPUT to the job output file}"
printf 'Tag %s, version %s, channel %s\n' "$tag" "$version" "$channel"
