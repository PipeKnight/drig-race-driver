"""Map project docs to game subsystems, for derive_code_regions.py and progress_report.py.

A symbols.tsv row names up to three docs; the first doc that maps to a subsystem decides. The table
is ordered: the first matching pattern wins. Docs in IGNORED cite addresses without describing a
subsystem (audits, plans, indexes) and are skipped.
"""
from __future__ import annotations

import re

SUBSYSTEMS = {
    "physics": "Physics & vehicle",
    "ai": "AI drivers",
    "race": "Race rules & career",
    "camera": "Camera & replay",
    "ui": "UI & front end",
    "audio": "Audio",
    "render": "Rendering & effects (game side)",
    "input": "Input & force feedback",
    "data": "Loading & data",
    "other": "Unassigned",
}

IGNORED = {"INDEX", "FIDELITY_BACKLOG", "TOOLCHAIN", "PHASE0", "IMPLEMENTATION_PLAN", "CAPTURE_BACKLOG",
           "RUNTIME_LIMITS_AUDIT", "FLOATING_AUDIT", "ANDROID", "DISK_USAGE", "COMPATIBILITY_MEMORY_PATCHES",
           "PROGRESS", "GRAPHICS_AUDIT", "GRAPHICS_ROUTE_AUDIT", "COLLISION_GAPS_RESEARCH"}

_RULES = [(k, re.compile(p)) for k, p in [
    ("race", r"^SPEECH_CAREER"),
    ("audio", r"AUDIO|^SPEECH|^MUSIC"),
    ("render", r"^TYRE_SMOKE|^CROWD|^TRACK_(LOD|ENVIRONMENT|VIS)|^ORIGINAL_POSTPROCESS|^GROUND_EFFECTS|^SUN_SHADOWS|"
               r"^CAR_(REFLECTION|LOD|SHADER|LIVERY)|^LAMP_REFLECTOR|^NIGHT_LIGHTS|^VISUAL_DAMAGE|^SOURCE_(VEGETATION|SKY)|"
               r"^WATER$|^SKY$|^LACETTI_GRAPHICS|^ROAD_MATERIAL|^STATIC_VIEWER|^RECTANGLE_CULL|^DONINGTON_ATMOSPHERE|"
               r"^ANTENNA|^GRAPHICS"),
    ("ai", r"^AI_|^FIRST_CORNER|^BRAKING_REFERENCE"),
    ("ui", r"^RACE_HUD|^FRONT_END|^CAREER_SCREEN|^SCREEN_FLOW|^LIVERY_CAROUSEL|^TEAM_LIVERY|^GARAGE_WORLD|^PAUSE_MENU"),
    ("camera", r"^CAMERA|^REPLAY|^COCKPIT"),
    ("race", r"^CAREER|^RACE_|^DISCIPLINES|^SERIES|^LE_MANS|^TOUGE|^DEMOLITION|^PROGRESS_AND_SPAWN|^GRID_POPULATION|"
             r"^LAUNCH_AND_GRID|^RESET_AND_RESPAWN|^FLASHBACK|^STREET_CIRCUITS|^FRAME_STEPPING|^LIVE_SPAWN|^SPA$"),
    ("input", r"^FORCE_FEEDBACK|^PLATFORMS_AND_INPUT|^AUTOSAVE_INPUT"),
    ("data", r"^LOADER|^TRACK_READERS|^SOURCE_\w*READER|^SOURCE_COLLISION_MESH"),
    ("physics", r"."),  # the remaining cited docs describe vehicle, contact, deformation and world physics
]]


def doc_names(doc_column: str) -> list[str]:
    """Doc basenames cited by a symbols.tsv doc column, in order, without IGNORED ones."""
    return [d for d in re.findall(r"docs/([A-Za-z0-9_]+)\.md", doc_column) if d not in IGNORED]


def subsystem_of(doc_column: str) -> str | None:
    for name in doc_names(doc_column):
        for key, rx in _RULES:
            if rx.search(name):
                return key
    return None
