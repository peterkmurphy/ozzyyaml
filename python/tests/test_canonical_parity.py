"""Cross-engine canonical dump parity (ozzyyaml vs PyYAML).

PyYAML is a **test-only** reference for the *canonical dump convention*.
YAML 1.2.2 does not define a canonical form; isityaml (and similar tools)
historically used PyYAML's `serialize_all(..., canonical=True)`. This test
locks ozzyyaml's `style="canonical"` to that convention except where
Core-schema vs YAML 1.1 resolver differences are documented in
`canonical_divergences.txt`.
"""

from __future__ import annotations

import difflib
from pathlib import Path

import pytest

yaml = pytest.importorskip("yaml")

import ozzyyaml  # noqa: E402

SUITE_ROOT = Path(__file__).resolve().parents[2] / "vendor" / "yaml-test-suite"
ALLOWLIST_PATH = Path(__file__).with_name("canonical_divergences.txt")


def valid_suite_ids(root: Path) -> list[str]:
    ids = []
    for d in root.iterdir():
        if not d.is_dir():
            continue
        if (
            (d / "in.yaml").is_file()
            and (d / "test.event").is_file()
            and not (d / "error").exists()
        ):
            ids.append(d.name)
    ids.sort()
    return ids


def load_allowlist(path: Path) -> dict[str, tuple[str, str]]:
    """Return {suite_id: (category, reason)}."""
    entries: dict[str, tuple[str, str]] = {}
    if not path.is_file():
        return entries
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(None, 2)
        if len(parts) < 3:
            raise AssertionError(
                f"allowlist entry must be '<ID> <category> <reason>', got: {raw!r}"
            )
        case_id, category, reason = parts
        entries[case_id] = (category, reason)
    return entries


def pyyaml_canonical(text: str) -> str:
    composition = list(yaml.compose_all(text))
    return yaml.serialize_all(composition, canonical=True, allow_unicode=True)


def ozzy_canonical(text: str) -> str:
    # Use the structured Value API so alias identity (Rc sharing) is preserved
    # through dump — native load()/dump_all() expands aliases into copies.
    docs = ozzyyaml.load_all_value(text)
    if not docs:
        return ""
    return "".join(ozzyyaml.dump_value(doc, style="canonical") for doc in docs)


def test_canonical_parity_vs_pyyaml():
    assert (SUITE_ROOT / "229Q").is_dir(), (
        "yaml-test-suite submodule missing; run `git submodule update --init`"
    )
    allowlist = load_allowlist(ALLOWLIST_PATH)
    # Closed set from the parity guide, plus justified Core-vs-1.1 / PyYAML
    # compose extensions documented in canonical_divergences.txt.
    allowed_categories = {
        "schema-timestamp",
        "schema-bool-11",
        "schema-int-11",
        "schema-float-11",
        "schema-set-11",  # YAML 1.1 !!set → Core !!map
        "schema-omap-11",  # YAML 1.1 !!omap → Core !!seq
        "schema-binary",  # !!binary → Core !!str
        "schema-local-tag",  # local/verbatim tags → Core tags
        "pyyaml-reject",  # suite case PyYAML cannot compose; ozzyyaml can
        "pyyaml-compose",  # PyYAML compose ≠ suite/YAML 1.2; ozzy matches suite
        "emit-wrap",  # known: width-80 double-quoted wrap (follow-up fix)
        "emit-anchor-order",  # known: PyYAML second-visit id order (follow-up fix)
        "native-load",  # ozzyyaml native load rejects (e.g. cyclic mapping key)
    }

    unexpected: list[str] = []
    stale: list[str] = []
    seen_allowlisted = 0

    for case_id in valid_suite_ids(SUITE_ROOT):
        text = (SUITE_ROOT / case_id / "in.yaml").read_text(encoding="utf-8")
        try:
            ozzy = ozzy_canonical(text)
        except Exception as e:  # noqa: BLE001
            if case_id in allowlist:
                category, _ = allowlist[case_id]
                if category == "native-load":
                    seen_allowlisted += 1
                    continue
            unexpected.append(f"{case_id}: ozzyyaml load/dump failed: {e}")
            continue

        try:
            ref = pyyaml_canonical(text)
        except Exception as e:  # noqa: BLE001
            if case_id in allowlist:
                category, _ = allowlist[case_id]
                if category == "pyyaml-reject":
                    seen_allowlisted += 1
                    continue
            unexpected.append(f"{case_id}: PyYAML compose/serialize failed: {e}")
            continue

        if ozzy == ref:
            if case_id in allowlist:
                stale.append(
                    f"{case_id}: allowlisted but outputs match — remove from allowlist"
                )
            continue

        if case_id not in allowlist:
            diff = "\n".join(
                difflib.unified_diff(
                    ref.splitlines(),
                    ozzy.splitlines(),
                    fromfile="pyyaml",
                    tofile="ozzyyaml",
                    lineterm="",
                )
            )
            unexpected.append(f"{case_id}: unexpected divergence\n{diff}")
            continue

        category, _reason = allowlist[case_id]
        if category not in allowed_categories:
            unexpected.append(
                f"{case_id}: allowlist category {category!r} not in {sorted(allowed_categories)}"
            )
            continue
        seen_allowlisted += 1

    assert not unexpected, (
        f"{len(unexpected)} unexpected canonical parity issues:\n"
        + "\n\n".join(unexpected[:40])
        + (f"\n... and {len(unexpected) - 40} more" if len(unexpected) > 40 else "")
    )
    assert not stale, "stale allowlist entries:\n" + "\n".join(stale)

    # Every allowlist ID must refer to a real suite case and be exercised.
    missing = sorted(set(allowlist) - set(valid_suite_ids(SUITE_ROOT)))
    assert not missing, f"allowlist IDs not in suite: {missing}"
