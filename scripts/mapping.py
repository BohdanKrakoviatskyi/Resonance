#!/usr/bin/env python3
"""Rebuilds docs/MAPPING.md: where each source file of the original app went.

A row is found by the source's name in a Rust file, then by the same file name; otherwise the
closest existing folder is given and marked with "~"."""
import collections, glob, os, re
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
rows = [m.groups() for m in re.finditer(r"^\| `([^`]+)`(?: 🔒)? \| (.*?) \| (.*?) \|$", open("docs/MAPPING.md").read(), re.M)]
rust = {p: open(p).read() for p in glob.glob("src/**/*.rs", recursive=True) if not re.search(r"tests?\.rs|snapshot|walkthrough", p)}
mention = collections.defaultdict(set)
for path, text in rust.items():
    for name in re.findall(r"([\w.-]+\.(?:tsx?|css|glsl))\b", text):
        mention[name].add(path)
snake = lambda n: re.sub(r"(?<=[a-z0-9])(?=[A-Z])|[-.]", "_", n).lower()
by_stem = collections.defaultdict(set)
for path in rust:
    parts = path[:-3].split("/")
    by_stem[parts[-2] if parts[-1] == "mod" else parts[-1]].add(path)
def near(source, found):
    words = {snake(w) for w in source.split("/")[:-1]}
    best = max(len(words & set(p.split("/"))) for p in found)
    return sorted(p for p in found if len(words & set(p.split("/"))) == best)[:3]
AREA = [("electron/compositor", None), ("server", None), ("electron", "src/app.rs"), ("rooms", None), ("human_check", None)]
out, stat = [], collections.Counter()
for source, _, tube in rows:
    base = os.path.basename(source); stem = snake(re.sub(r"\.\w+$", "", base)); stem2 = re.sub(r"^use_", "", stem)
    found = mention.get(base) or by_stem.get(stem) or by_stem.get(stem2)
    if found:
        cell = "<br>".join(f"`{p}`" for p in near(source, found)); stat["точно"] += 1
    else:
        folders = [snake(w) for w in source.split("/")[:-1]]
        hit = next((d for w in reversed(folders) for d in (f"src/features/{w}", f"src/{w}", f"src/shell/{w}") if os.path.isdir(d)), None)
        if hit: cell = f"~ `{hit}/`"; stat["папка"] += 1
        else: cell = "не перенесён отдельным файлом"; stat["нет"] += 1
    out.append(f"| `{source}` | {cell} | {tube} |")
head = """# Таблица соответствия файлов

Собрана `scripts/mapping.py` по готовому коду. «~ папка»: файл растворён в модуле этой папки, точного соответствия скрипт не нашёл. «Не перенесён отдельным файлом»: код Electron, сервера оригинала или Linux-композиторов, либо его работу делает сам GPUI; см. `PORTING.md`. 🔒: нужен вход в аккаунт YouTube.

| Исходный файл | Файл в Rust/GPUI | InnerTube |
|---|---|---|
"""
open("docs/MAPPING.md", "w").write(head + "\n".join(out) + "\n")
print(len(rows), dict(stat))
