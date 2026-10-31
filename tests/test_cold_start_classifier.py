"""
Offline tests for the verify-cold-start failure classifier in the justfile
(brain #4159 / #4494).

The classifier is a block of shell inside the recipe, so it is extracted by its
own markers and run under bash against canned cargo output. No network, no
cargo. If either marker moves, the extraction fails loudly (a test error, not a
silent pass).
"""

import re
import subprocess
from pathlib import Path

import pytest

JUSTFILE = Path(__file__).resolve().parent.parent / "justfile"
START = "    is_regression=0"
END = "    if ! grep -qE 'test result: ok\\. 4 passed"

DECODE_LINE = (
    "cold start must succeed from an empty install directory, got a non-hash-pin "
    "error instead: error decoding response body for url "
    "(https://api.github.com/repos/theseus-rs/postgresql-binaries/releases?page=1&per_page=100)"
)


def _classifier_block() -> str:
    lines = JUSTFILE.read_text().splitlines()
    start = [i for i, l in enumerate(lines) if l == START]
    end = [i for i, l in enumerate(lines) if l.startswith(END)]
    assert len(start) == 1 and len(end) == 1 and start[0] < end[0], (start, end)
    return "\n".join(lines[start[0] : end[0]])


def classify(output: str) -> str:
    """Return the GATE line the classifier prints for a failing run."""
    script = 'code=1\noutput="$(cat)"\n' + _classifier_block() + "\n"
    r = subprocess.run(
        ["bash", "-c", script], input=output, capture_output=True, text=True, check=False
    )
    assert r.returncode == 1, r
    gate = [l for l in r.stdout.splitlines() if l.startswith("GATE cold-start")]
    assert len(gate) == 1, r.stdout
    return gate[0]


def test_decode_body_gets_its_own_label():
    g = classify(DECODE_LINE)
    assert "#4494 signature" in g and "does NOT qualify" in g


def test_decode_body_label_distinct_from_4159_label():
    assert "matches the #4159 signature" not in classify(DECODE_LINE)


def test_version_not_found_keeps_4159_label():
    g = classify('ArchiveError(VersionNotFound("=16.4.0"))')
    assert "matches the #4159 signature" in g


def test_hash_pin_error_is_regression():
    assert (
        classify("HashPinError { kind: Postgres }\n" + DECODE_LINE)
        == "GATE cold-start FAIL (regression)"
    )


def test_apparatus_wins_over_decode_body():
    g = classify("403 Forbidden\n" + DECODE_LINE)
    assert g.startswith("GATE cold-start FAIL (network/rate-limit")


VERSION_LINE = 'ArchiveError(VersionNotFound("=16.4.0"))'

# Panic messages from postgres_engine_cold_start.rs, HashPinError's Display and
# postgresql_archive 0.22.0's error.rs.
INTEGRITY_LINES = [
    "HashPinError { kind: Postgres }",
    "hash-pin mismatch for 'postgres': expected aa got bb",
    "start() must refuse when the postgres binary no longer matches its pinned hash",
    "expected a hash-pin refusal, got a different error type: boom",
    "expected a hash MISMATCH on the tampered (but present) file",
    "expected a read-error/absence (the library is genuinely missing, not merely wrong)",
    "must be a genuine hash mismatch, not a coincidental equal value",
    "ArchiveError(ArchiveHashMismatch { .. })",
    "Archive hash [aa] does not match expected hash [bb]",
    "ArchiveError(AssetHashNotFound(..))",
    "asset hash not found for asset 'postgresql.tar.gz'",
]


def test_integrity_strings_still_exist_in_the_cold_start_suite():
    source = (JUSTFILE.parent / "libs/mnemra-host/tests/postgres_engine_cold_start.rs").read_text()
    # Drop comment lines so a comment cannot stand in for a reworded panic, then
    # join `\` line continuations.
    code = "\n".join(l for l in source.splitlines() if not l.lstrip().startswith("//"))
    code = re.sub(r"\\\n\s*", "", code)
    wanted = [
        "HashPinError",
        "start() must refuse",
        "expected a hash-pin refusal",
        "expected a hash MISMATCH",
        "expected a read-error/absence",
        "genuine hash mismatch",
    ]
    assert [w for w in wanted if w not in code] == []


@pytest.mark.parametrize("known", [DECODE_LINE, VERSION_LINE], ids=["decode", "version"])
@pytest.mark.parametrize("integrity", INTEGRITY_LINES)
def test_integrity_text_beats_both_rerun_labels(known, integrity):
    for output in (f"{known}\n{integrity}", f"{integrity}\n{known}"):
        assert classify(output) == "GATE cold-start FAIL (regression)"


@pytest.mark.parametrize("known", [DECODE_LINE, VERSION_LINE], ids=["decode", "version"])
def test_rerun_labels_state_their_limits(known):
    g = classify(known)
    assert "only if EVERY failed test shows this signature" in g
    assert "does not rule out a regression" in g


def test_template_failure_message_is_not_integrity_text():
    g = classify(
        "template cold start must succeed to build the shared install tree (the error "
        "below says whether it was a hash-pin refusal or a download failure): " + VERSION_LINE
    )
    assert "matches the #4159 signature" in g


def test_unrecognized_shape_is_conservative():
    assert "unrecognized failure shape" in classify("assertion failed: left == right")


@pytest.mark.parametrize(
    "line",
    [
        # right phrase, different repository
        "error decoding response body for url (https://api.github.com/repos/portalcorp/pgvector_compiled/releases?page=1&per_page=100)",
        # right repository, different endpoint
        "error decoding response body for url (https://api.github.com/repos/theseus-rs/postgresql-binaries/issues)",
        # bare phrase, no URL
        "error decoding response body",
        # other decode error
        "error decoding something for url (https://api.github.com/repos/theseus-rs/postgresql-binaries/releases?page=1)",
        # tag lookup under the releases path, not the list
        "error decoding response body for url (https://api.github.com/repos/theseus-rs/postgresql-binaries/releases/tags/16.4.0)",
        # a version that is not one of the two pins
        'ArchiveError(VersionNotFound("=16.5.0"))',
        "version not found for '=16.5.0'",
    ],
)
def test_near_misses_do_not_get_the_concession(line):
    g = classify(line)
    assert "#4494" not in g and "#4159" not in g
    assert "unrecognized failure shape" in g
