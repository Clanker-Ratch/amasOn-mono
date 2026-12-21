#!/usr/bin/env bash
# Prints a short hash of the sources an image is built from, used as its tag.
# Git object ids are content hashes, so the same sources give the same tag on
# any commit: Deploy skips the build when that tag already exists, even if the
# run that built it was cancelled or the change came in an older push.
set -euo pipefail

case "${1:-}" in
	# The root .dockerignore decides what crates/Dockerfile can see.
	api | auth-service | shipments-api | simulator | mail-service | files-service) paths=(.dockerignore Cargo.toml Cargo.lock crates) ;;
	web) paths=(web) ;;
	deploy) paths=(infra/deploy) ;;
	*)
		echo "usage: $0 api|auth-service|shipments-api|simulator|mail-service|files-service|web|deploy" >&2
		exit 1
		;;
esac

git ls-tree HEAD -- "${paths[@]}" | sha256sum | cut -c1-16
