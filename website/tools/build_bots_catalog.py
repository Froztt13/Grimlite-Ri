#!/usr/bin/env python3
"""Builds the static bot catalog, clean downloads, and ZIP archives for the website.

Run from the repository root:
    python3 website/tools/build_bots_catalog.py
"""
from __future__ import annotations

import json
import re
import shutil
import zipfile
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[2]
BOTS_DIR = ROOT / "bots"
SITE_DIR = ROOT / "website"
DOWNLOADS_DIR = SITE_DIR / "downloads" / "bots"
FILES_DIR = DOWNLOADS_DIR / "files"
OUT_JS = SITE_DIR / "assets" / "data" / "bots-data.js"

CATEGORY_META = {
    "Archmage": {
        "title": "Archmage",
        "badge": "Class & Saga",
        "description": "Bot scripts for the ArchMage class questline, Trials of the Book of Arcana, and Unbound Thread farming.",
        "icon": "🔥",
    },
    "Darkon": {
        "title": "Darkon",
        "badge": "Saga & Class",
        "description": "Darkon saga storylines, Banana quests (Arcangrove, Portal Maze, Tower of Doom), class quests and rewards.",
        "icon": "🌑",
    },
    "Echo's King": {
        "title": "Echo's King",
        "badge": "Gear Farm",
        "description": "Farming scripts for Echo's King rewards such as Alden's Liberation Armor and the Royal Dragon Sword.",
        "icon": "👑",
    },
    "Kathool": {
        "title": "Kathool",
        "badge": "JSON Config",
        "description": "JSON zone/quest configs for the Kathool Adept zones (Sunlight, Twilight, Midnight, Abyssal, Trench Observatory). Reference .json files, not .gbot — see the download page for usage notes.",
        "icon": "🐙",
    },
    "LOO": {
        "title": "Lord of Order",
        "badge": "Class Questline",
        "description": "The complete 1–10 Lord of Order class questline, from Heart of Servitude to The Final Challenge.",
        "icon": "⚖️",
    },
    "LR": {
        "title": "Legion Revenant",
        "badge": "Class & Token",
        "description": "Dark Token, Li farming and Legion Revenant quest helpers for the Seraphic Wardage storyline.",
        "icon": "🩸",
    },
    "Lae": {
        "title": "Lae / Dark Knight",
        "badge": "Questline",
        "description": "A Dark Knight quest series, Grace Orb, Vindicator Crest, Nauthiz Hollow Soul farm and related gear quests.",
        "icon": "🗡️",
    },
    "Maid": {
        "title": "Maid Remake",
        "badge": "Party Configs",
        "description": "Ready-made Maid Remake configs (JSON) and helper bot for Ascended Eclipse and Ultra Gramiel party roles.",
        "icon": "🛡️",
    },
    "Malgor": {
        "title": "Malgor",
        "badge": "Ultra / Questline",
        "description": "Malgor questline and Ultra Malgor related farming scripts, including Elemental Core, Prismatic Seams and Unbound Thread.",
        "icon": "💀",
    },
    "VDK": {
        "title": "Verus DoomKnight",
        "badge": "Class Questline",
        "description": "Verus DoomKnight (VDK) class quest scripts 9411–9419 — Body, Soul and Domination through Unleash Doom.",
        "icon": "⚔️",
    },
    "General": {
        "title": "General",
        "badge": "Misc",
        "description": "Standalone scripts placed at the root of the bots folder, such as the Combat Trophy Captain-only bot.",
        "icon": "📦",
    },
}

CATEGORY_ORDER = [
    "Archmage", "Darkon", "Echo's King", "Kathool", "LOO",
    "LR", "Lae", "Maid", "Malgor", "VDK", "General",
]


def rtf_to_text(value: str) -> str:
    """Best-effort RTF-to-plain-text conversion for .gbot Description fields."""
    if not value:
        return ""
    value = value.strip()
    if not value.startswith("{\\rtf"):
        return value.strip()
    text = value
    text = re.sub(r"\\'([0-9a-fA-F]{2})", lambda m: bytes([int(m.group(1), 16)]).decode("cp1252", "ignore"), text)
    # \uN? unicode escapes (N is signed 16-bit)
    def _uni(m: re.Match) -> str:
        n = int(m.group(1))
        if n < 0:
            n += 65536
        try:
            return chr(n)
        except ValueError:
            return ""
    text = re.sub(r"\\u(-?\d+)\??", _uni, text)
    text = re.sub(r"\\par\b", "\n", text)
    text = re.sub(r"\\line\b", "\n", text)
    text = re.sub(r"\\tab\b", " ", text)
    text = re.sub(r"\\[a-zA-Z]+-?\d* ?", "", text)
    text = text.replace("\\{", "{").replace("\\}", "}").replace("\\\\", "\\")
    text = re.sub(r"[{}]", "", text)
    # Drop RTF font/style noise leaked when font tables contain plain text
    text = re.sub(r"Microsoft Sans Serif;?|Riched20[^\n]*|;;", "", text)
    lines = [re.sub(r"\s+", " ", ln).strip() for ln in text.splitlines()]
    lines = [ln for ln in lines if ln and ln not in {"Description", "Author"} and not ln.startswith("\\*")]
    return "\n".join(lines).strip()


def clean_description(desc: str) -> str:
    txt = rtf_to_text(desc)
    txt = re.sub(r"\n{2,}", "\n", txt).strip()
    if txt.lower() in {"description", "author", "-"}:
        return ""
    # Some scripts use placeholder description text like "Author/Description"
    return txt[:600]


def human_size(size: int) -> str:
    if size < 1024:
        return f"{size} B"
    return f"{size / 1024:.1f} KB"


def zip_dir(zip_path: Path, entries: list[tuple[Path, str]], root_name: str) -> None:
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for src, arc in entries:
            zf.write(src, f"{root_name}/{arc}")


def main() -> None:
    if FILES_DIR.exists():
        shutil.rmtree(FILES_DIR)
    FILES_DIR.mkdir(parents=True, exist_ok=True)
    for old in DOWNLOADS_DIR.glob("*.zip"):
        old.unlink()

    categories: list[dict] = []
    all_entries: list[tuple[Path, str]] = []
    total_files = 0
    total_gbot = 0

    # Root-level bot files belong to the "General" category
    root_sources: dict[str, list[Path]] = {}
    for p in sorted(BOTS_DIR.iterdir(), key=lambda p: p.name.lower()):
        if p.is_file() and p.name != ".DS_Store":
            root_sources.setdefault("General", []).append(p)

    for cat_name in CATEGORY_ORDER:
        cat_dir = BOTS_DIR / cat_name
        if cat_name != "General" and not cat_dir.exists():
            continue
        out_cat_dir = FILES_DIR / cat_name
        out_cat_dir.mkdir(parents=True, exist_ok=True)
        files: list[dict] = []
        zip_entries: list[tuple[Path, str]] = []

        if cat_name == "General":
            src_files = root_sources.get("General", [])
            cat_dir = BOTS_DIR  # root-level relative paths
        else:
            src_files = sorted(
                (
                    p for p in cat_dir.rglob("*")
                    if p.is_file() and p.name != ".DS_Store"
                ),
                key=lambda p: str(p.relative_to(cat_dir)).lower(),
            )

        for src in src_files:
            rel = src.relative_to(cat_dir).as_posix()
            dest = out_cat_dir / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dest)

            ext = src.suffix.lower()
            size = src.stat().st_size
            author = ""
            description = ""
            command_count = None
            if ext == ".gbot":
                total_gbot += 1
                try:
                    data = json.loads(src.read_text(encoding="utf-8-sig"))
                    author = str(data.get("Author", "") or "").strip()
                    description = clean_description(str(data.get("Description", "") or ""))
                    cmds = data.get("Commands", {})
                    if isinstance(cmds, dict):
                        cmds = cmds.get("$values", [])
                    if isinstance(cmds, list):
                        command_count = len(cmds)
                except Exception:
                    description = ""
            elif ext == ".json":
                try:
                    data = json.loads(src.read_text(encoding="utf-8-sig"))
                    if isinstance(data, dict) and "name" in data and "commands" in data:
                        description = str(data.get("name", ""))
                        if isinstance(data.get("commands"), list):
                            command_count = len(data["commands"])
                except Exception:
                    pass
            elif ext == ".txt":
                try:
                    first = [ln.strip() for ln in src.read_text(encoding="utf-8-sig").splitlines() if ln.strip()]
                    description = " · ".join(first[:4])[:220]
                except Exception:
                    pass

            file_type = {".gbot": "gbot", ".json": "json", ".txt": "txt"}.get(ext, ext.lstrip(".") or "file")
            files.append({
                "name": src.name,
                "rel": rel,
                "type": file_type,
                "size": size,
                "sizeLabel": human_size(size),
                "author": author,
                "description": description,
                "commands": command_count,
                "href": "downloads/bots/files/" + quote(f"{cat_name}/{rel}"),
                "directLoadable": ext == ".gbot",
            })
            zip_entries.append((src, rel))
            all_entries.append((src, f"{cat_name}/{rel}"))
            total_files += 1

        zip_name = f"{cat_name.replace(' ', '-').replace(chr(39), '').lower()}-bots.zip"
        zip_path = DOWNLOADS_DIR / zip_name
        zip_dir(zip_path, zip_entries, f"Grimlite-Ri-Bots/{cat_name}")

        meta = CATEGORY_META.get(cat_name, {
            "title": cat_name,
            "badge": "Bots",
            "description": "Bot scripts and configs.",
            "icon": "📁",
        })
        categories.append({
            "id": cat_name,
            "title": meta["title"],
            "badge": meta["badge"],
            "description": meta["description"],
            "icon": meta["icon"],
            "count": len(files),
            "zip": f"downloads/bots/{zip_name}",
            "zipSize": human_size(zip_path.stat().st_size),
            "files": files,
        })

    all_zip = DOWNLOADS_DIR / "grimlite-ri-bots-all.zip"
    zip_dir(all_zip, all_entries, "Grimlite-Ri-Bots")

    payload = {
        "generated": "static",
        "totals": {
            "files": total_files,
            "gbot": total_gbot,
            "categories": len(categories),
            "allZipSize": human_size(all_zip.stat().st_size),
        },
        "allZip": "downloads/bots/grimlite-ri-bots-all.zip",
        "categories": categories,
    }
    OUT_JS.parent.mkdir(parents=True, exist_ok=True)
    OUT_JS.write_text(
        "// Auto-generated by website/tools/build_bots_catalog.py — do not edit by hand.\n"
        "window.GRIMLITE_BOTS = " + json.dumps(payload, indent=2, ensure_ascii=False) + ";\n",
        encoding="utf-8",
    )
    print(f"Built catalog: {total_files} files ({total_gbot} .gbot) across {len(categories)} categories")
    print(f"Catalog: {OUT_JS}")
    print(f"All ZIP: {all_zip} ({human_size(all_zip.stat().st_size)})")


if __name__ == "__main__":
    main()
