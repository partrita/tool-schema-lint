from __future__ import annotations

import re
from pathlib import Path

from tool_schema_lint import rules as rules_module
from tool_schema_lint.rules import RULES, RULES_BY_ID, SEVERITIES, SEVERITY_ORDER


def test_rule_ids_are_unique():
    ids = [rule.id for rule in RULES]
    assert len(ids) == len(set(ids))


def test_rule_names_are_unique():
    names = [rule.name for rule in RULES]
    assert len(names) == len(set(names))


def test_rule_ids_follow_the_numbering_scheme():
    for rule in RULES:
        assert re.fullmatch(r"TSL\d{3}", rule.id), rule.id


def test_severities_are_valid():
    for rule in RULES:
        assert rule.severity in SEVERITY_ORDER


def test_every_rule_has_text():
    for rule in RULES:
        assert rule.summary
        assert rule.why
        assert rule.fix
        assert rule.category


def test_rules_by_id_matches_catalog():
    assert set(RULES_BY_ID) == {rule.id for rule in RULES}
    for rule in RULES:
        assert RULES_BY_ID[rule.id] is rule


def test_rules_by_id_keeps_catalog_order():
    assert list(RULES_BY_ID) == [rule.id for rule in RULES]


def test_every_catalog_rule_is_emitted_by_checks():
    checks_source = Path(rules_module.__file__).with_name("checks.py").read_text(encoding="utf-8")
    used = set(re.findall(r'"(TSL\d{3})"', checks_source))
    assert used == set(RULES_BY_ID), f"catalog/checks mismatch: {set(RULES_BY_ID) ^ used}"


def test_severity_order_is_high_medium_low():
    assert SEVERITIES == ("high", "medium", "low")
    assert SEVERITY_ORDER["high"] > SEVERITY_ORDER["medium"] > SEVERITY_ORDER["low"]
