#!/usr/bin/env python3
"""
Script auxiliar OPCIONAL e estritamente OFFLINE para migrar artefatos legados
do CloneChat (Reversa/) e versões legadas TeleDisco v0.9.2 para o banco unificado SQLite
state.db do MauMauGram.

Nunca e executado durante operacao normal de GUI, WebDAV, FUSE ou MTProto.
"""
import argparse
import csv
import json
import sqlite3
from pathlib import Path


def ensure_schema(conn: sqlite3.Connection) -> None:
    conn.execute("PRAGMA journal_mode=WAL;")
    conn.execute(
        """
        CREATE TABLE IF NOT EXISTS clone_items (
            source_chat_id INTEGER NOT NULL,
            source_topic_id INTEGER NOT NULL DEFAULT 0,
            dest_scope_hash INTEGER NOT NULL DEFAULT 0,
            source_msg_id INTEGER NOT NULL,
            job_id TEXT NOT NULL DEFAULT 'legacy-import',
            dest_msg_id INTEGER NOT NULL DEFAULT 0,
            media_kind TEXT NOT NULL DEFAULT 'unknown',
            state TEXT NOT NULL,
            error_code TEXT NOT NULL DEFAULT '',
            error_detail TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (source_chat_id, source_topic_id, dest_scope_hash, source_msg_id)
        );
        """
    )


def migrate_vini3_cache(cache_db: Path, target: sqlite3.Connection, src_chat_id: int) -> int:
    if not cache_db.exists():
        return 0
    src = sqlite3.connect(str(cache_db))
    rows = src.execute("SELECT message_id FROM processed").fetchall()
    src.close()
    inserted = 0
    for (msg_id,) in rows:
        cur = target.execute(
            """
            INSERT OR IGNORE INTO clone_items
            (source_chat_id, source_topic_id, dest_scope_hash, source_msg_id, media_kind, state)
            VALUES (?, 0, 0, ?, 'legacy', 'done')
            """,
            (src_chat_id, int(msg_id)),
        )
        inserted += cur.rowcount
    return inserted


def migrate_cloneplan_csv(csv_path: Path, target: sqlite3.Connection, src_chat_id: int) -> int:
    if not csv_path.exists():
        return 0
    inserted = 0
    with csv_path.open("r", encoding="utf-8", newline="") as f:
        reader = csv.DictReader(f)
        for row in reader:
            msg_id = int(row.get("id") or 0)
            if msg_id <= 0:
                continue
            cloned = row.get("clone") == "1"
            downloaded = row.get("download") == "1"
            state = "done" if cloned else ("downloaded" if downloaded else "queued")
            cur = target.execute(
                """
                INSERT OR IGNORE INTO clone_items
                (source_chat_id, source_topic_id, dest_scope_hash, source_msg_id, media_kind, state)
                VALUES (?, 0, 0, ?, ?, ?)
                """,
                (src_chat_id, msg_id, row.get("type") or "unknown", state),
            )
            inserted += cur.rowcount
    return inserted


def main() -> None:
    parser = argparse.ArgumentParser(description="Migra dados legados offline para MauMauGram state.db")
    parser.add_argument("--state-db", required=True, help="Caminho para state.db do MauMauGram")
    parser.add_argument("--source-chat-id", type=int, default=0, help="ID numerico do canal legado (ex.: -100...)")
    parser.add_argument("--legacy-cache-db", help="Caminho para cache.db do CloneChat_Vini3")
    parser.add_argument("--legacy-cloneplan-csv", help="Caminho para cloneplan_*.csv do CloneChat_Picasso")
    parser.add_argument("--inspect-messages-json", help="Resume contagem por tipo de messages_*.json")
    args = parser.parse_args()

    conn = sqlite3.connect(args.state_db)
    ensure_schema(conn)

    if args.legacy_cache_db:
        n = migrate_vini3_cache(Path(args.legacy_cache_db), conn, args.source_chat_id)
        print(f"[cache.db] Migrados {n} itens para chat_id={args.source_chat_id}")

    if args.legacy_cloneplan_csv:
        n = migrate_cloneplan_csv(Path(args.legacy_cloneplan_csv), conn, args.source_chat_id)
        print(f"[cloneplan.csv] Migrados {n} itens para chat_id={args.source_chat_id}")

    if args.inspect_messages_json:
        data = json.loads(Path(args.inspect_messages_json).read_text(encoding="utf-8"))
        print(f"[messages.json] Total de registros lidos: {len(data)}")

    conn.commit()
    conn.close()


if __name__ == "__main__":
    main()
