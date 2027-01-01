#!/usr/bin/env python3
"""Negative tests for the hooks checks in validate.py (epic #230): the real extension
passes, and each broken hooks declaration is refused with the expected message.
"""
import pathlib
import shutil
import subprocess
import sys
import tempfile

import yaml

here = pathlib.Path(__file__).resolve().parent.parent
validator = here / "scripts" / "validate.py"
errors = []


def fail(message):
    errors.append(message)


def run_validator(root):
    return subprocess.run(
        [sys.executable, "-I", str(validator), str(root)],
        capture_output=True,
        text=True,
    )


def fresh(tmp):
    dest = pathlib.Path(tmp) / "r"
    if dest.exists():
        shutil.rmtree(dest)
    shutil.copytree(
        here,
        dest,
        ignore=shutil.ignore_patterns(".git", "target", "dist", "__pycache__"),
    )
    return dest


def mutate(dest, fn):
    path = dest / "hooks" / "github.yaml"
    doc = yaml.safe_load(path.read_text())
    fn(doc)
    path.write_text(yaml.safe_dump(doc, sort_keys=False, allow_unicode=True))


def expect(name, root, message):
    result = run_validator(root)
    if result.returncode == 0:
        fail(f"{name}: passed")
    elif message not in result.stderr:
        fail(f"{name}: expected {message!r}, got {result.stderr.strip()}")


with tempfile.TemporaryDirectory() as tmp:
    root = fresh(tmp)
    result = run_validator(root)
    if result.returncode != 0:
        fail(f"the extension itself is invalid: {result.stderr.strip()}")

    root = fresh(tmp)
    mutate(root, lambda d: d["registration"].update(credential_slot="nope"))
    expect("bad-credential-slot", root, "credential_slot nope")

    root = fresh(tmp)
    mutate(root, lambda d: d["registration"]["targets"].update(parameter="nope"))
    expect("bad-targets-parameter", root, "targets parameter nope")

    root = fresh(tmp)
    # The real declaration is component_list (epic 230 preview feedback): without a
    # component there is no list_targets op to offer targets from.
    mutate(root, lambda d: d.pop("component", None))
    expect("component-list-without-component", root, "component_list needs a component")

    root = fresh(tmp)
    mutate(root, lambda d: d.update(integration="nope"))
    expect("bad-integration", root, "integration nope")

    root = fresh(tmp)
    mutate(root, lambda d: d["component"].update(path="hooks/nope"))
    expect("missing-component", root, "component path hooks/nope does not exist")

    root = fresh(tmp)
    mutate(root, lambda d: d["types"][0].update(name="other.pull_request"))
    expect("bad-type-prefix", root, "must start with github.")

    root = fresh(tmp)
    mutate(root, lambda d: d["types"][1].update(name=d["types"][0]["name"]))
    expect("duplicate-type", root, "duplicate type github.pull_request")

    root = fresh(tmp)
    mutate(root, lambda d: d.update(component=None) or d.pop("component", None))
    expect("component-mode-without-component", root, "no component is declared")

    root = fresh(tmp)
    # An invalid JSON Schema (a property schema whose `type` is unknown) is refused.
    mutate(root, lambda d: d["types"][0]["schema"]["properties"]["action"].update(type="nope"))
    expect("bad-schema", root, "schema is invalid")

if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print("hooks tests passed")
