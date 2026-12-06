#!/usr/bin/env bash
# Runs on every boot, so it only sets values: running it twice changes nothing.
set -euo pipefail

git config --global --replace-all credential.helper store
git config --global user.name {{params.git_name | shell}}
git config --global user.email {{params.git_email | shell}}
