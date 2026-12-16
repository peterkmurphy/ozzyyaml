"""Acceptance tests for frozen mapping keys (workorder Step 2.5)."""

import ozzyyaml
import pytest


def test_mapping_key_and_sequence_key_do_not_collide():
    """`{a: b}` as a key must not equal `[[a, b]]` as a key."""
    map_key_doc = ozzyyaml.load("? {a: b}\n: v1\n")
    seq_key_doc = ozzyyaml.load("? [[a, b]]\n: v2\n")
    map_key = next(iter(map_key_doc))
    seq_key = next(iter(seq_key_doc))
    assert map_key != seq_key
    assert type(map_key) is ozzyyaml.FrozenMap
    assert type(seq_key) is tuple
    assert map_key_doc[map_key] == "v1"
    assert seq_key_doc[seq_key] == "v2"


@pytest.mark.parametrize("style", ["flow", "block", "canonical"])
def test_complex_key_roundtrip_preserves_key_type(style):
    """load → dump → load keeps mapping vs sequence key types (Q9WF / LX3P-shaped)."""
    cases = [
        ("? {a: b}\n: ok\n", ozzyyaml.FrozenMap),
        ("? [a, b]\n: ok\n", tuple),
        # Q9WF shape: mapping-as-key
        ("{ first: Sammy, last: Sosa }:\n  hr: 65\n", ozzyyaml.FrozenMap),
        # LX3P shape: sequence-as-key
        ("[flow]: block\n", tuple),
    ]
    for text, key_type in cases:
        data = ozzyyaml.load(text)
        key = next(iter(data))
        assert type(key) is key_type
        dumped = ozzyyaml.dump(data, style=style)
        again = ozzyyaml.load(dumped)
        again_key = next(iter(again))
        assert type(again_key) is key_type
        assert again_key == key
        assert again[again_key] == data[key]


def test_reordered_mapping_keys_compare_equal():
    a = ozzyyaml.load("? {a: 1, b: 2}\n: x\n")
    b = ozzyyaml.load("? {b: 2, a: 1}\n: x\n")
    assert next(iter(a)) == next(iter(b))
    assert hash(next(iter(a))) == hash(next(iter(b)))


def test_frozen_map_lookup_api():
    data = ozzyyaml.load("? {a: 1, b: 2}\n: ok\n")
    key = next(iter(data))
    assert isinstance(key, ozzyyaml.FrozenMap)
    assert set(key.keys()) == {"a", "b"}
    assert key["a"] == 1
    assert key["b"] == 2
    assert len(key) == 2
    assert "a" in key
    assert "c" not in key


def test_cycle_in_mapping_key_errors():
    # Self-referential collection as a key cannot be made hashable.
    with pytest.raises(ozzyyaml.OzzyYamlError):
        ozzyyaml.load("? &k [*k]\n: v\n")


def test_scalar_keys_untouched():
    data = ozzyyaml.load("{a: 1, 'b': 2, 3: 4}\n")
    assert data == {"a": 1, "b": 2, 3: 4}
