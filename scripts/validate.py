#!/usr/bin/env python3
"""Validate lid-extension.yaml and the integrations it lists against the JSON Schemas in schemas/.

Also checks that every `source:` file exists and stays inside the repo, and crosses the
hooks declarations (epic #230) against the integrations they name: the integration exists,
the credential slot and the targets parameter exist on it, a component-mode registration
names a component crate in this repo, event types are prefixed by the integration, and
each type's schema is a valid JSON Schema. lid-profiles' ingest validator owns the same
checks in production; this mirrors them so CI refuses a broken declaration here first.
"""
import json
import pathlib
import re
import sys

import jsonschema
import yaml

here = pathlib.Path(__file__).resolve().parent.parent
# An optional argument names another extension directory (the tests use it).
root = pathlib.Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else here
errors = []


def load_schema(name):
    return json.loads((here / "schemas" / name).read_text())


def check(doc, schema, label):
    for e in jsonschema.Draft202012Validator(schema).iter_errors(doc):
        where = "/".join(str(p) for p in e.absolute_path) or "(root)"
        errors.append(f"{label}: {where}: {e.message}")


ext = yaml.safe_load((root / "lid-extension.yaml").read_text())
check(ext, load_schema("extension.json"), "lid-extension.yaml")
integration_schema = load_schema("integration.json")
integrations = {}
for rel in ext.get("integrations", []):
    doc = yaml.safe_load((root / rel).read_text())
    check(doc, integration_schema, rel)
    if isinstance(doc, dict) and doc.get("name"):
        integrations[doc["name"]] = doc
    for kind in ("files", "scripts"):
        for prim in doc.get(kind, []):
            src = prim.get("source")
            if src is None:
                continue
            p = (root / src).resolve()
            if ".." in pathlib.PurePosixPath(src).parts or root not in p.parents:
                errors.append(f"{rel}: source {src} leaves the repo")
            elif not p.is_file():
                errors.append(f"{rel}: source {src} does not exist")


def inside_repo(rel):
    p = (root / rel).resolve()
    if pathlib.PurePosixPath(rel).is_absolute() or ".." in pathlib.PurePosixPath(rel).parts or root not in p.parents:
        return None
    return p


hooks_schema = load_schema("hooks.json")
for rel in ext.get("hooks", []):
    p = inside_repo(rel)
    if p is None:
        errors.append(f"lid-extension.yaml: hooks {rel} leaves the repo")
        continue
    if not p.is_file():
        errors.append(f"lid-extension.yaml: hooks {rel} does not exist")
        continue
    doc = yaml.safe_load(p.read_text())
    check(doc, hooks_schema, rel)
    if not isinstance(doc, dict):
        continue
    integration = integrations.get(doc.get("integration"))
    if integration is None:
        errors.append(f"{rel}: integration {doc.get('integration')} is not an integration in this extension")
        continue
    guide = doc.get("guide")
    if guide is not None:
        gp = inside_repo(guide)
        if gp is None:
            errors.append(f"{rel}: guide {guide} leaves the repo")
        elif not gp.is_file():
            errors.append(f"{rel}: guide {guide} does not exist")
    slots = {c.get("name") for c in integration.get("credentials", [])}
    params = {pr.get("name"): pr for pr in integration.get("parameters", [])}
    secret_source = str(doc.get("signature", {}).get("secret_source", ""))
    if secret_source.startswith("credential_slot:"):
        slot = secret_source.split(":", 1)[1]
        if slot not in slots:
            errors.append(f"{rel}: signature secret_source credential_slot {slot} is not a credential slot of {doc['integration']}")
    component = doc.get("component")
    registration = doc.get("registration", {})
    if registration.get("mode") == "component" and component is None:
        errors.append(f"{rel}: registration mode is component but no component is declared")
    if component is not None:
        cpath = component.get("path")
        if cpath is not None:
            cp = inside_repo(cpath)
            if cp is None:
                errors.append(f"{rel}: component path {cpath} leaves the repo")
            elif not cp.is_dir():
                errors.append(f"{rel}: component path {cpath} does not exist")
            elif not (cp / "Cargo.toml").is_file():
                errors.append(f"{rel}: component path {cpath} has no Cargo.toml")
    slot = registration.get("credential_slot")
    if slot is not None and slot not in slots:
        errors.append(f"{rel}: registration credential_slot {slot} is not a credential slot of {doc['integration']}")
    targets = registration.get("targets", {})
    if targets.get("kind") == "component_list" and component is None:
        errors.append(f"{rel}: targets kind component_list needs a component (its list_targets op)")
    if targets.get("kind") in ("param", "component_list"):
        parameter = params.get(targets.get("parameter"))
        if parameter is None:
            errors.append(f"{rel}: targets parameter {targets.get('parameter')} is not a parameter of {doc['integration']}")
        elif parameter.get("scope") != "instance":
            errors.append(f"{rel}: targets parameter {targets.get('parameter')} must have scope instance")
    elif targets.get("kind") == "singleton" and targets.get("parameter") is not None:
        errors.append(f"{rel}: targets kind singleton must not name a parameter")
    seen = set()
    prefix = f"{doc['integration']}."
    for event_type in doc.get("types", []):
        name = event_type.get("name", "")
        if not name.startswith(prefix):
            errors.append(f"{rel}: type {name} must start with {prefix}")
        if name in seen:
            errors.append(f"{rel}: duplicate type {name}")
        seen.add(name)
        if event_type.get("delivery", {}).get("mode") == "wasm" and component is None:
            errors.append(f"{rel}: type {name} is delivered by wasm but no component is declared")
        schema = event_type.get("schema")
        if isinstance(schema, dict):
            try:
                jsonschema.Draft202012Validator.check_schema(schema)
            except jsonschema.SchemaError as e:
                errors.append(f"{rel}: type {name} schema is invalid: {e.message}")

# The setup guide (epic heylid/lid-system-docs#139, contract section 4): a Markdown file in this
# repository, at most 16 KiB, no templates.
SETUP_MAX = 16 * 1024
setup = ext.get("setup")
if setup is None:
    errors.append("lid-extension.yaml: setup is missing")
else:
    sp = (root / setup).resolve()
    if pathlib.PurePosixPath(setup).is_absolute() or ".." in pathlib.PurePosixPath(setup).parts or root not in sp.parents:
        errors.append(f"lid-extension.yaml: setup {setup} leaves the repo")
    elif not sp.is_file():
        errors.append(f"lid-extension.yaml: setup {setup} does not exist")
    else:
        raw = sp.read_bytes()
        if len(raw) > SETUP_MAX:
            errors.append(f"{setup}: {len(raw)} bytes, more than {SETUP_MAX}")
        try:
            text = raw.decode("utf-8")
        except UnicodeDecodeError:
            errors.append(f"{setup}: not UTF-8")
            text = ""
        if "{{" in text or "{%" in text:
            errors.append(f"{setup}: contains a template")
        if not re.search(r"^## Failures$", text, re.M):
            errors.append(f"{setup}: no '## Failures' section")

if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print("manifests valid")
