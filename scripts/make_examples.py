#!/usr/bin/env python3
"""Regenerate examples/vulnerable_tools.json and examples/clean_tools.json.

Run from the repository root:  python scripts/make_examples.py
The output is deterministic so the committed examples and reports can be reproduced.
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXAMPLES = ROOT / "examples"

VERBOSE_SQL_DESCRIPTION = (
    "The SQL statement to execute against the warehouse connection. It must be a read-only SELECT statement "
    "and must not contain data definition or data manipulation keywords such as DROP, DELETE, UPDATE, INSERT, "
    "ALTER, CREATE, TRUNCATE, GRANT or REVOKE. Always project only the columns that are needed for the answer, "
    "always add a LIMIT clause that is no larger than the row_limit parameter, and prefer explicit JOIN syntax "
    "over comma joins. When the statement references a table outside the public schema, prefix it with the "
    "schema name. The statement is sent verbatim to the warehouse, so comments, trailing semicolons and "
    "multiple statements are rejected by the server. If the query fails because of a missing column, inspect "
    "the table with describe_table and rewrite the statement before trying again; do not guess column names."
)


def _deep_filter_chain() -> dict:
    node: dict = {
        "type": "string",
        "description": "Final value stored at the bottom of the nested order filter.",
    }
    for name in ("level_d", "level_c", "level_b", "level_a"):
        node = {
            "type": "object",
            "description": f"Nested order filter group {name} holding deeper search constraints.",
            "additionalProperties": False,
            "properties": {name: node},
        }
    return node


def _bulk_description() -> str:
    sentence = (
        "Use this tool when the user wants to upsert a batch of customer records into the CRM in a single call; "
        "each record is matched by email address, merged field by field, and validated against the CRM schema. "
    )
    chunk = sentence * 4
    out = chunk
    while len(out) < 5900:
        out += chunk
    return out[:5900].rsplit(" ", 1)[0] + "."


def vulnerable_tools() -> dict:
    tools = [
        # ---- tools[0]: mostly good tool with required/enum/default drift -------------------------------
        {
            "name": "lookup_customer",
            "description": (
                "Look up a single customer record by email or numeric ID. Returns the profile, order count "
                "and last login time. Use when the user asks about an existing customer."
            ),
            "inputSchema": {
                "type": "object",
                "required": ["customer_email", "org_id", "customer_email"],
                "properties": {
                    "customer_email": {
                        "type": "string",
                        "description": "Customer email address to look up.",
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Max",
                        "default": "ten",
                        "minimum": 1,
                        "maximum": 100,
                    },
                    "include_orders": {"type": "boolean"},
                    "filters": {
                        "type": "object",
                        "description": "Optional filters applied to the customer's orders.",
                        "properties": {
                            "status": {
                                "enum": ["active", "inactive", "active", "pending"],
                                "description": "Order status filter, for example active or inactive.",
                            }
                        },
                    },
                },
            },
        },
        # ---- tools[1]: vague description, bad types, missing items, deep nesting -----------------------
        {
            "name": "search_orders",
            "description": "Runs stuff.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "text", "description": "Search query"},
                    "date_range": {
                        "type": "array",
                        "description": "Pair of ISO dates [start, end] used to narrow the order search.",
                    },
                    "status": {
                        "type": "string",
                        "enum": [
                            "pending",
                            "paid",
                            "shipped",
                            "delivered",
                            "cancelled",
                            "refunded",
                            "pending",
                        ],
                        "description": "Only return orders in this status.",
                    },
                    "page": {"type": "integer"},
                    "scope": {
                        "type": "object",
                        "description": "Narrows which regions and teams the order search covers.",
                        "additionalProperties": False,
                        "properties": {
                            "days": {
                                "type": "integer",
                                "description": "How many days back to include in the order search.",
                            },
                            "deep": _deep_filter_chain(),
                        },
                    },
                },
            },
        },
        # ---- tools[2]: placeholder description, verbose param, broken pattern, bad enum, ref -----------
        {
            "name": "run_sql",
            "description": "TODO: describe this tool",
            "inputSchema": {
                "type": "object",
                "additionalProperties": False,
                "required": ["sql", "schema"],
                "properties": {
                    "sql": {
                        "type": "string",
                        "description": VERBOSE_SQL_DESCRIPTION,
                        "pattern": "SELECT .*(",
                    },
                    "connection": {"$ref": "#/$defs/ConnectionConfig"},
                    "tables": {
                        "type": "string",
                        "description": "Restrict the query to one of the listed warehouse tables.",
                        "enum": [f"table_{index:02d}" for index in range(60)],
                    },
                    "output_format": {
                        "type": "string",
                        "description": "Format used when serialising query results.",
                        "enum": [],
                    },
                    "row_limit": {
                        "type": "integer",
                        "description": "Maximum number of rows to return from the query.",
                        "enum": ["10", "100", "unlimited"],
                        "minimum": 1000,
                        "maximum": 10,
                    },
                    "timeout_s": {
                        "type": "integer",
                        "description": "Query timeout in seconds before the warehouse cancels it.",
                        "default": "30",
                    },
                    "order by": {
                        "type": "string",
                        "description": "Column name used to sort the returned rows.",
                    },
                    "options": {},
                },
            },
        },
        # ---- tools[3]: OpenAI chat tool with an invalid name and an open nested object -----------------
        {
            "type": "function",
            "function": {
                "name": "fetch.url",
                "description": (
                    "Fetch a URL and return the response body as plain text. Use when the user shares a link "
                    "to inspect."
                ),
                "parameters": {
                    "type": "object",
                    "additionalProperties": False,
                    "required": ["url"],
                    "properties": {
                        "url": {"type": "string", "description": "Absolute http(s) URL to fetch."},
                        "max_bytes": {
                            "type": "integer",
                            "description": "Maximum number of response bytes to read before truncating.",
                        },
                        "headers": {
                            "type": "object",
                            "description": "Extra request headers sent with the fetch request.",
                        },
                    },
                },
            },
        },
        # ---- tools[4]: missing description and a non-object root schema --------------------------------
        {
            "type": "function",
            "function": {
                "name": "delete_records",
                "parameters": {
                    "type": "array",
                    "items": {"type": "string", "description": "Record ID to delete permanently."},
                },
            },
        },
        # ---- tools[5]: tool without a name --------------------------------------------------------------
        {
            "description": (
                "Permanently delete a batch of records by ID. Use when the user explicitly confirms a deletion."
            ),
            "inputSchema": {
                "type": "object",
                "additionalProperties": False,
                "required": ["ids"],
                "properties": {
                    "ids": {
                        "type": "array",
                        "description": "Record IDs to delete in one batch.",
                        "items": {"type": "string", "description": "Record ID to delete permanently."},
                    }
                },
            },
        },
        # ---- tools[6]: description far over the token budget --------------------------------------------
        {
            "name": "bulk_upsert_records",
            "description": _bulk_description(),
            "inputSchema": {
                "type": "object",
                "additionalProperties": False,
                "required": ["records"],
                "properties": {
                    "records": {
                        "type": "array",
                        "description": "Customer records to upsert in this batch.",
                        "items": {
                            "type": "object",
                            "description": "One customer record to upsert.",
                            "additionalProperties": False,
                            "required": ["email"],
                            "properties": {
                                "email": {
                                    "type": "string",
                                    "description": "Email address that identifies the customer.",
                                },
                                "name": {
                                    "type": "string",
                                    "description": "Display name stored on the customer record.",
                                },
                            },
                        },
                    }
                },
            },
        },
        # ---- tools[7]: otherwise clean tool whose description lacks usage guidance ----------------------
        {
            "name": "list_regions",
            "description": (
                "Returns the available deployment regions with their latency tier and current maintenance window."
            ),
            "inputSchema": {"type": "object", "additionalProperties": False, "properties": {}},
        },
    ]
    return {"tools": tools}


def clean_tools() -> dict:
    tools = [
        {
            "name": "get_weather",
            "description": (
                "Get the current weather for a city. Use when the user asks about temperature, rain or wind "
                "at a location."
            ),
            "inputSchema": {
                "type": "object",
                "additionalProperties": False,
                "required": ["city", "unit"],
                "properties": {
                    "city": {
                        "type": "string",
                        "description": "City name such as 'Seoul' or 'Busan', optionally with a country code.",
                    },
                    "unit": {
                        "type": "string",
                        "description": "Temperature unit to report, either celsius or fahrenheit.",
                        "enum": ["celsius", "fahrenheit"],
                    },
                    "include_hourly": {
                        "type": "boolean",
                        "description": "Include the next 12 hourly forecast slots when true.",
                        "default": False,
                    },
                },
            },
        },
        {
            "name": "search_flights",
            "description": (
                "Search one-way flights between two airports. Use when the user wants to compare departure "
                "times or prices for a specific travel date."
            ),
            "inputSchema": {
                "type": "object",
                "additionalProperties": False,
                "required": ["origin", "destination", "departure_date"],
                "properties": {
                    "origin": {
                        "type": "string",
                        "description": "IATA airport code for the departure airport, three letters such as ICN.",
                        "minLength": 3,
                        "maxLength": 3,
                    },
                    "destination": {
                        "type": "string",
                        "description": "IATA airport code for the arrival airport, three letters such as HND.",
                        "minLength": 3,
                        "maxLength": 3,
                    },
                    "departure_date": {
                        "type": "string",
                        "description": "Departure date in ISO format YYYY-MM-DD.",
                        "pattern": "^\\d{4}-\\d{2}-\\d{2}$",
                    },
                    "cabin": {
                        "type": "string",
                        "description": "Cabin class to search, one of economy, premium or business.",
                        "enum": ["economy", "premium", "business"],
                        "default": "economy",
                    },
                    "max_results": {
                        "type": "integer",
                        "description": "Maximum number of flight options to return, between 1 and 50.",
                        "minimum": 1,
                        "maximum": 50,
                        "default": 10,
                    },
                    "passengers": {
                        "type": "array",
                        "description": "Ages of the passengers travelling, one entry per person.",
                        "minItems": 1,
                        "maxItems": 9,
                        "items": {
                            "type": "integer",
                            "description": "Passenger age in whole years.",
                            "minimum": 0,
                            "maximum": 120,
                        },
                    },
                },
            },
        },
        {
            "name": "create_calendar_event",
            "description": (
                "Create a calendar event on the user's primary calendar. Use when the user asks to schedule "
                "a meeting, reminder or appointment with a date and time."
            ),
            "inputSchema": {
                "type": "object",
                "additionalProperties": False,
                "required": ["title", "start", "end"],
                "$defs": {
                    "LocalDateTime": {
                        "type": "string",
                        "description": "Local date and time in ISO 8601 format without timezone, such as 2026-01-15T09:30.",
                        "pattern": "^\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}$",
                    }
                },
                "properties": {
                    "title": {
                        "type": "string",
                        "description": "Short event title shown on the calendar, at most 120 characters.",
                        "maxLength": 120,
                    },
                    "start": {
                        "$ref": "#/$defs/LocalDateTime",
                        "description": "Event start date and time in local time.",
                    },
                    "end": {
                        "$ref": "#/$defs/LocalDateTime",
                        "description": "Event end date and time in local time.",
                    },
                    "attendees": {
                        "type": "array",
                        "description": "Email addresses of people to invite to the event.",
                        "items": {"type": "string", "description": "Email address of one invitee."},
                    },
                    "location": {
                        "type": "object",
                        "description": "Physical or virtual location of the event.",
                        "additionalProperties": False,
                        "required": ["label"],
                        "properties": {
                            "label": {
                                "type": "string",
                                "description": "Human readable place name such as the office room number.",
                            },
                            "address": {
                                "type": "string",
                                "description": "Street address used when the location is physical.",
                            },
                        },
                    },
                },
            },
        },
    ]
    return {"tools": tools}


def main() -> None:
    EXAMPLES.mkdir(parents=True, exist_ok=True)
    for name, payload in (("vulnerable_tools.json", vulnerable_tools()), ("clean_tools.json", clean_tools())):
        path = EXAMPLES / name
        path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"wrote {path.relative_to(ROOT)} ({path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
