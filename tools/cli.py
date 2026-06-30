#!/usr/bin/env python3
"""
HyperQL CLI — интерфейс командной строки для HyperQL Database
"""

import sys
import subprocess
import os
from typing import Optional, List, Dict


def bold(s: str) -> str:
    return f"\033[1m{s}\033[0m"

def green(s: str) -> str:
    return f"\033[92m{s}\033[0m"

def yellow(s: str) -> str:
    return f"\033[93m{s}\033[0m"

def red(s: str) -> str:
    return f"\033[91m{s}\033[0m"

def cyan(s: str) -> str:
    return f"\033[96m{s}\033[0m"


class HyperQLClient:
    def __init__(self, engine: str = "in_memory"):
        self.engine = engine
        self.connected = False
        self.tables: List[str] = []
        self.schemas: Dict[str, List[str]] = {}

    def connect(self, conn_string: Optional[str] = None) -> str:
        if conn_string:
            self.engine = "postgres"
            self.conn_string = conn_string
            self.connected = True
            return f"Connected to PostgreSQL: {conn_string}"
        self.engine = "in_memory"
        self.connected = True
        return "Connected to in-memory engine"

    def execute(self, query: str) -> dict:
        if not self.connected:
            return {"error": "Not connected. Use .connect first."}
        if self.engine == "in_memory":
            return self._execute_in_memory(query)
        return self._execute_postgres(query)

    def _execute_in_memory(self, query: str) -> dict:
        q = query.strip().lower()
        parts = query.strip().split()
        if not parts:
            return {"error": "Empty query"}
        cmd = parts[0].upper()
        if cmd == "FIND" or cmd == "SELECT":
            table = parts[1] if len(parts) > 1 else ""
            if table and table in self.schemas:
                cols = self.schemas[table]
                return {"columns": cols, "rows": [], "message": f"Scanned table '{table}'"}
            return {"error": f"Table '{table}' not found"}
        if cmd == "CREATE":
            table = parts[2] if len(parts) > 2 else ""
            if table:
                self.tables.append(table)
                self.schemas[table] = ["id"]
                return {"message": f"Table '{table}' created"}
            return {"error": "Invalid CREATE syntax"}
        if cmd == "SHOW" and "TABLES" in q:
            return {"tables": self.tables}
        return {"error": f"Unknown command: {cmd}"}

    def _execute_postgres(self, query: str) -> dict:
        return {"message": f"PostgreSQL execution not implemented: {query[:50]}..."}

    def list_tables(self) -> List[str]:
        return self.tables

    def get_schema(self, table: str) -> Optional[List[str]]:
        return self.schemas.get(table)

    def explain(self, query: str) -> dict:
        return {
            "query": query,
            "plan": "SCAN -> FILTER -> PROJECT",
            "optimizer_notes": ["No indexes available", "Sequential scan recommended"],
        }


# --- REPL ---

COMMANDS = {
    ".connect": "Connect to a database (.connect postgres://...)",
    ".tables": "List all tables",
    ".schema": "Show schema of a table (.schema table_name)",
    ".explain": "Show query plan (.explain FIND users ...)",
    ".status": "Show connection status",
    ".version": "Show version info",
    ".clear": "Clear screen",
    ".help": "Show this help",
    ".exit": "Exit HyperQL CLI",
}


def print_help():
    print(f"\n  {bold('HyperQL CLI Commands')}")
    print(f"  {'─' * 50}")
    for cmd, desc in COMMANDS.items():
        print(f"  {cyan(cmd):<20} {desc}")
    print(f"\n  {bold('HyperQL Query Example:')}")
    print(f"  {green('FIND users WHERE age > 18 SHOW name, email SORT name ASC')}")
    print()


def print_banner():
    print(f"\n  {bold('╔════════════════════════════════════╗')}")
    print(f"  {bold('║')}        {cyan('HyperQL CLI v0.2')}         {bold('║')}")
    print(f"  {bold('║')}    {yellow('Next-Gen Database Terminal')}    {bold('║')}")
    print(f"  {bold('╚════════════════════════════════════╝')}")
    print(f"\n  Type {green('.help')} for commands or enter a HyperQL query.")
    print()


def repl():
    client = HyperQLClient()
    client.connect()
    print_banner()

    while True:
        try:
            line = input(f"\n{cyan('hyperql')}> ").strip()
        except (EOFError, KeyboardInterrupt):
            print(f"\n{yellow('Goodbye!')}")
            break

        if not line:
            continue

        if line == ".exit" or line == ".quit":
            print(f"{yellow('Goodbye!')}")
            break

        if line == ".help":
            print_help()
            continue

        if line == ".clear":
            os.system("clear" if os.name == "posix" else "cls")
            print_banner()
            continue

        if line == ".version":
            print(f"  HyperQL CLI v0.2 — Core v0.2.0 — Engine: {green(client.engine)}")
            continue

        if line == ".status":
            status = green("connected") if client.connected else red("disconnected")
            print(f"  Status: {status}")
            print(f"  Engine: {yellow(client.engine)}")
            print(f"  Tables: {len(client.tables)}")
            continue

        if line == ".tables":
            tables = client.list_tables()
            if tables:
                print(f"  {bold('Tables:')}")
                for t in tables:
                    print(f"    ├ {cyan(t)}")
            else:
                print(f"  {yellow('No tables found.')}")
            continue

        if line.startswith(".schema"):
            parts = line.split()
            if len(parts) < 2:
                print(f"  {red('Usage: .schema <table_name>')}")
                continue
            table = parts[1]
            schema = client.get_schema(table)
            if schema:
                print(f"  {bold(f'Schema: {table}')}")
                for col in schema:
                    print(f"    ├ {col}")
            else:
                print(f"  {red(f'Table \"{table}\" not found')}")
            continue

        if line.startswith(".explain"):
            query = line[len(".explain "):] if len(line) > 8 else ""
            if not query:
                print(f"  {red('Usage: .explain <query>')}")
                continue
            result = client.explain(query)
            print(f"\n  {bold('Query Plan:')}")
            print(f"    {result['plan']}")
            print(f"\n  {bold('Optimizer Notes:')}")
            for note in result['optimizer_notes']:
                print(f"    ├ {yellow(note)}")
            continue

        if line.startswith(".connect"):
            parts = line.split(maxsplit=1)
            conn_str = parts[1] if len(parts) > 1 else None
            msg = client.connect(conn_str)
            print(f"  {green(msg)}")
            continue

        if line.startswith("."):
            print(f"  {red(f'Unknown command: {line}')}")
            print(f"  Type {green('.help')} for available commands")
            continue

        result = client.execute(line)
        if "error" in result:
            print(f"  {red(result['error'])}")
        elif "message" in result:
            print(f"  {green(result['message'])}")
        elif "tables" in result:
            if result["tables"]:
                print(f"  {bold('Tables:')}")
                for t in result["tables"]:
                    print(f"    ├ {cyan(t)}")
            else:
                print(f"  {yellow('No tables')}")
        elif "columns" in result:
            print(f"  {bold('Columns:')} {', '.join(cyan(c) for c in result['columns'])}")


def main():
    if len(sys.argv) > 1:
        client = HyperQLClient()
        client.connect()
        query = " ".join(sys.argv[1:])
        result = client.execute(query)
        if "error" in result:
            print(red(result["error"]), file=sys.stderr)
            sys.exit(1)
        print(result.get("message", ""))
        return

    repl()


if __name__ == "__main__":
    main()
