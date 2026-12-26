#!/usr/bin/env python3
"""Validate event fixtures, all runtime migrations, ER sources, and build configuration."""
from __future__ import annotations

import copy
import json
import re
import sqlite3
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def load_json(relative: str):
    return json.loads((ROOT / relative).read_text(encoding="utf-8"))


def check_schema(rows: list[dict]) -> tuple[bool, int]:
    schema = load_json("contracts/normalized-event.schema.json")
    try:
        import jsonschema
    except ImportError as exc:
        raise RuntimeError("JSON Schema validation is required. Install requirements-dev.txt into .venv (see CONTRIBUTING.md).") from exc

    jsonschema.Draft202012Validator.check_schema(schema)
    validator = jsonschema.Draft202012Validator(schema, format_checker=jsonschema.FormatChecker())
    for row in rows:
        validator.validate(row)

    invalid = []
    negative = copy.deepcopy(rows[0])
    negative["payload"]["value"] = -1
    invalid.append(negative)
    fractional = copy.deepcopy(rows[0])
    fractional["payload"]["value"] = 0.5
    invalid.append(fractional)
    unknown_numeric = copy.deepcopy(rows[0])
    unknown_numeric["quality"] = "unknown"
    invalid.append(unknown_numeric)
    attributed_account = copy.deepcopy(rows[6])
    attributed_account["scope"]["projectId"] = "project-example"
    invalid.append(attributed_account)
    invalid_quota_scope = copy.deepcopy(rows[5])
    invalid_quota_scope["scope"] = copy.deepcopy(rows[0]["scope"])
    invalid.append(invalid_quota_scope)
    wrong_unit = copy.deepcopy(rows[0])
    wrong_unit["payload"]["unit"] = "USD"
    invalid.append(wrong_unit)
    for row in invalid:
        require(not validator.is_valid(row), f"Invalid event accepted: {row['eventId']}")
    return True, len(invalid)


def source_key(row: dict) -> str:
    source = row["source"]
    return ":".join(source[k] for k in ("adapter", "channel", "streamId", "epoch"))


def check_aggregation(rows: list[dict]) -> tuple[int, int, int]:
    """Only a fixture oracle for the documented examples, not a production reducer."""
    seen = set()
    series = {}
    buckets = {}
    final_activity = "unknown"
    for row in rows:
        identity = (source_key(row), row["dedupKey"])
        if identity in seen:
            continue
        seen.add(identity)
        scope, payload, source = row["scope"], row["payload"], row["source"]
        if scope["kind"] == "run":
            require(scope["id"] == scope["runId"], "Run scope identity mismatch")
        if scope["kind"] == "account":
            require(all(scope[k] is None for k in ("projectId", "taskId", "runId")), "Account misattribution")
        if row["eventType"] == "activity.changed":
            final_activity = payload["state"]
        if row["eventType"] != "usage.observed" or payload["value"] is None:
            continue
        key = (scope["kind"], scope["id"], payload["metric"], payload["model"], source_key(row))
        if payload["mode"] == "bucket_snapshot":
            require(payload["periodEnd"] > payload["periodStart"], "Invalid bucket period")
            buckets[(key, payload["periodStart"], payload["periodEnd"])] = payload["value"]
        elif payload["mode"] == "counter_cumulative":
            previous = series.get(key)
            if previous and source["sequence"] is not None and source["sequence"] <= previous[0]:
                continue
            if previous and payload["value"] < previous[1]:
                continue
            require(payload["coverage"] == "complete_for_run", "Fixture expects a known baseline")
            series[key] = (source["sequence"], payload["value"])
        else:
            raise AssertionError("This bundle's oracle intentionally covers the supplied cumulative fixtures only")

    local = sum(value for key, (_, value) in series.items() if key[0] == "run")
    account = sum(value for (key, _, _), value in buckets.items() if key[0] == "account")
    expected = load_json("examples/expected-results.json")
    require(local == expected["localInputTokensAfterDedupAndEpochAggregation"], "Double count/epoch error")
    require(account == expected["accountBucketTokens"], "Account bucket error")
    require(final_activity == expected["finalActivityState"], "Response state error")
    require(expected["taskAutoClosed"] is False, "Response must not auto-close the task")
    return len(seen), local, account


def check_runtime_constraints(db: sqlite3.Connection, rows: list[dict]) -> None:
    stamp = "2026-11-24T23:00:00Z"
    db.execute("INSERT INTO projects (id,canonical_path,git_root,display_name,timezone,created_at,updated_at) VALUES (?, ?, NULL, ?, ?, ?, ?)",
               ("project-example", "/example/project", "Example", "Asia/Tokyo", stamp, stamp))
    db.execute("INSERT INTO tasks (id,project_id,title,objective,status,pending_reason,revision,created_at,updated_at) VALUES (?, ?, ?, ?, ?, NULL, 1, ?, ?)",
               ("task-example", "project-example", "Example", "Fixture", "in_progress", stamp, stamp))
    db.execute("INSERT INTO sessions (id,task_id,adapter,account_id,native_session_id,profile_snapshot_json,created_at,archived_at) VALUES (?, ?, ?, NULL, NULL, ?, ?, NULL)",
               ("session-example", "task-example", "claude_code", "{}", stamp))
    db.execute("INSERT INTO runs (id,session_id,adapter,executable_path,cwd,process_state,started_at,capability_snapshot_json) VALUES (?,?,?,?,?,?,?,?)",
               ("run-example-1", "session-example", "claude_code", "/example/claude", "/example/project", "running", stamp, "{}"))
    inserted = 0
    for row in rows:
        scope = row["scope"]
        try:
            db.execute("""INSERT INTO observations VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
                       (row["eventId"], source_key(row), row["dedupKey"], row["schemaVersion"], row["eventType"],
                        scope["kind"], scope["id"], scope["projectId"], scope["taskId"], scope["runId"],
                        row["observedAt"], row["receivedAt"], row["quality"], json.dumps(row),))
            inserted += 1
        except sqlite3.IntegrityError:
            # Only the documented retransmission may fail its unique constraint.
            require(row["eventId"] == "evt-003-retry", "Unexpected SQL constraint failure")
    require(inserted == 9, "SQL dedup did not reject exactly one retransmission")
    require(not db.execute("PRAGMA foreign_key_check").fetchall(), "Foreign-key integrity error")
    for statement, params in [
        ("UPDATE tasks SET status='invented' WHERE id=?", ("task-example",)),
        ("UPDATE observations SET scope_kind='account' WHERE event_id=?", ("evt-001",)),
        ("UPDATE runs SET session_id='missing' WHERE id=?", ("run-example-1",)),
    ]:
        db.execute("SAVEPOINT negative_check")
        try:
            db.execute(statement, params)
        except sqlite3.IntegrityError:
            pass
        else:
            raise AssertionError(f"Invalid SQL mutation accepted: {statement}")
        finally:
            db.execute("ROLLBACK TO negative_check")
            db.execute("RELEASE negative_check")
    first = rows[0]
    receipt = (source_key(first), first["dedupKey"], first["eventId"], first["observedAt"], first["receivedAt"])
    db.execute("INSERT INTO ingest_receipts VALUES (?,?,?,?,?)", receipt)
    db.execute("DELETE FROM observations WHERE event_id=?", (first["eventId"],))
    try:
        db.execute("INSERT INTO ingest_receipts VALUES (?,?,?,?,?)", receipt)
    except sqlite3.IntegrityError:
        pass
    else:
        raise AssertionError("Retention removed replay protection")


def check_build_env() -> str:
    """cargo の MACOSX_DEPLOYMENT_TARGET が tauri の最小 macOS と同じか（違うと切り替えのたびに作り直しになる。DEC-20261212-reuse-build-cache）。"""
    minimum = load_json("src-tauri/tauri.conf.json")["bundle"]["macOS"]["minimumSystemVersion"]
    config = (ROOT / ".cargo/config.toml").read_text(encoding="utf-8")
    found = re.search(r'^MACOSX_DEPLOYMENT_TARGET\s*=\s*"([^"]+)"', config, flags=re.M)
    require(found is not None, ".cargo/config.toml に MACOSX_DEPLOYMENT_TARGET がない")
    require(found.group(1) == minimum,
            f".cargo/config.toml の MACOSX_DEPLOYMENT_TARGET（{found.group(1)}）が tauri.conf.json の minimumSystemVersion（{minimum}）と違う")
    return minimum


def runtime_schema() -> tuple[sqlite3.Connection, int]:
    """Apply exactly the migration list compiled into Db, including table rebuilds."""
    source = (ROOT / "crates/yoke-core/src/persistence/db.rs").read_text(encoding="utf-8")
    filenames = re.findall(r'include_str!\("migrations/([^"/]+\.sql)"\)', source)
    directory = ROOT / "crates/yoke-core/src/persistence/migrations"
    require(filenames == sorted(p.name for p in directory.glob("*.sql")), "Migration list and files differ")
    db = sqlite3.connect(":memory:")
    db.execute("PRAGMA foreign_keys=OFF")
    version = 0
    for filename in filenames:
        number = int(filename[:3])
        require(number == version + 1, "Migration sequence has a gap")
        db.executescript((directory / filename).read_text(encoding="utf-8"))
        require(not db.execute("PRAGMA foreign_key_check").fetchall(), f"Broken FK after {filename}")
        db.execute(f"PRAGMA user_version={number}")
        version = number
    db.execute("PRAGMA foreign_keys=ON")
    return db, version


def check_er_diagrams(db: sqlite3.Connection, document: str, sources: list[str]) -> tuple[int, int, int]:
    tables = {r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")}
    columns = {t: {c[1]: c for c in db.execute(f'PRAGMA table_info("{t}")')} for t in tables}
    fks = {t: {f[3]: (f[2], f[4]) for f in db.execute(f'PRAGMA foreign_key_list("{t}")')} for t in tables}
    unique = {}
    for table in tables:
        unique[table] = set()
        pks = [c[1] for c in columns[table].values() if c[5]]
        if len(pks) == 1:
            unique[table].add(pks[0])
        for index in db.execute(f'PRAGMA index_list("{table}")'):
            if index[2] and not index[4]:
                fields = list(db.execute(f'PRAGMA index_info("{index[1]}")'))
                if len(fields) == 1:
                    unique[table].add(fields[0][2])
    seen, links = set(), set()
    column_count = 0
    require(bool(sources), "No ER diagram sources")
    for block in sources:
        require(block.startswith("erDiagram\n"), "Unsupported ER source")
        for table, body in re.findall(r'^    (\w+) \{\n(.*?)^    \}', block, re.M | re.S):
            require(table in tables, f"Unknown ER table: {table}")
            seen.add(table)
            for line in body.strip().splitlines():
                match = re.match(r'^\s*(\w+)\s+(\w+)(.*)$', line)
                require(match is not None, f"Unknown ER attribute syntax: {line}")
                datatype, name, flags = match.groups()
                require(name in columns[table], f"Unknown ER column: {table}.{name}")
                col = columns[table][name]
                require(datatype == col[2], f"ER type differs: {table}.{name}")
                require(bool(re.search(r'\bPK\b', flags)) == bool(col[5]), f"ER PK differs: {table}.{name}")
                require(bool(re.search(r'\bFK\b', flags)) == (name in fks[table]), f"ER FK differs: {table}.{name}")
                if re.search(r'\bUK\b', flags):
                    require(name in unique[table], f"ER UK differs: {table}.{name}")
                if "nullable" in flags:
                    require(not col[3] and not col[5], f"ER nullability differs: {table}.{name}")
                column_count += 1
        for parent, left, kind, right, child, column in re.findall(r'^    (\w+) ([|o}{]+)(--|\.\.)([|o}{]+) (\w+) : (\w+)$', block, re.M):
            require(child in fks and column in fks[child], f"Unknown ER relation: {child}.{column}")
            require(fks[child][column][0] == parent, f"ER target differs: {child}.{column}")
            col = columns[child][column]
            require(left == ("||" if col[3] or col[5] else "o|"), f"ER parent cardinality differs: {child}.{column}")
            require(right == ("o|" if column in unique[child] else "o{"), f"ER child cardinality differs: {child}.{column}")
            require(kind == ("--" if col[5] else ".."), f"ER identifying relation differs: {child}.{column}")
            links.add((child, column, parent))
    supplement = set(re.findall(r'^\| `(\w+)` \|', document, re.M))
    require(seen | supplement == tables, f"ER table coverage differs: missing={tables - (seen | supplement)}, extra={(seen | supplement) - tables}")
    require(not (seen & supplement), "A supporting table duplicates an ER table")
    require(links == {(t, c, f[0]) for t in tables for c, f in fks[t].items()}, "ER relation coverage differs")
    declared = re.search(r'全(\d+)テーブル', document)
    require(declared is not None and int(declared[1]) == len(tables), "Documented runtime table count is stale")
    return len(tables), len(links), column_count


def main() -> None:
    rows = [json.loads(line) for line in (ROOT / "examples/events.jsonl").read_text(encoding="utf-8").splitlines() if line]
    full_schema, negatives = check_schema(rows)
    unique, local, account = check_aggregation(rows)
    db, version = runtime_schema()
    try:
        check_runtime_constraints(db, rows)
        document = (ROOT / "docs/04-data-and-events.md").read_text(encoding="utf-8")
        declared = re.search(r'schema v(\d+)', document)
        require(declared is not None and int(declared[1]) == version, "Documented schema version is stale")
        sources = [p.read_text(encoding="utf-8") for p in sorted((ROOT / "docs/diagrams").glob("er-*.mmd"))]
        tables, relations, columns = check_er_diagrams(db, document, sources)
    finally:
        db.close()
    print(json.dumps({"result": "PASS", "fullJsonSchema": full_schema, "rejectedInvalidEvents": negatives,
                      "fixtureEvents": len(rows), "uniqueEvents": unique,
                      "runtimeSchemaVersion": version, "runtimeTables": tables, "erRelations": relations, "erColumns": columns,
                      "localInputTokens": local, "accountBucketTokensSeparate": account,
                      "macosDeploymentTarget": check_build_env(), "applicationTested": False}, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
