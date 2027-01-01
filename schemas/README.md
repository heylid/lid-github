# Vendored schemas

`extension.json` and `integration.json` are copies of `schemas/` in the private
`heylid/lid-profiles` repository, which owns them (epic 99 contract, section 1.4). They are
copied here because this public repository's CI cannot read a private one. Copy them from
the lid-profiles commit this repository's pinned commit is built against, and name that
commit here.

Copied from: heylid/lid-profiles at 17265326901f83118e3b130cbf7bc499cae9cbe4
(branch `epic-139-onboarding`, epic heylid/lid-system-docs#139: `main` plus the `setup` key of
`extension.json`). Re-vendor from `main` once that branch has merged.

`hooks.json` is the exception for now: it is this repository's CI schema for the hooks
declaration shape (epic heylid/lid-system-docs#230, IN1) as declared in `hooks/github.yaml`,
written before lid-profiles' ingest lands. `extension.json`'s `hooks` key is the matching
additive change. Re-vendor both from lid-profiles once its hooks ingest merges, and reconcile
any spelling differences there (see `hooks/component/README.md`, "Contract assumptions").
