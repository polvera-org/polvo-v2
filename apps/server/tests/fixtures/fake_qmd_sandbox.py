#!/usr/bin/env python3
"""Stands in for the sandbox in the wiki search tests: installs nothing, and runs a qmd that finds
notes holding any word of the query. A query with the word "crash" makes this qmd exit, and
a wiki with a `.slow-start` file makes it start in 3 s. It indexes the extensions in the
`{…}` of the `--mask` that Polvo passes, or `.md`. It gets <guest folder>=<host folder>…,
then -- and what to run."""
import json, os, re, sys, time

split = sys.argv.index("--")
folders = dict(arg.split("=", 1) for arg in sys.argv[1:split])
command = sys.argv[-1]


def index(wiki, idx, exts):
    notes = []
    for root, _, files in os.walk(wiki):
        for name in sorted(files):
            if name.rsplit(".", 1)[-1] in exts:
                path = os.path.join(root, name)
                rel = os.path.relpath(path, wiki)
                notes.append({"file": "wiki/" + rel, "body": open(path).read()})
    with open(os.path.join(idx, "notes.json"), "w") as f:
        json.dump(notes, f)


def search(idx, query, limit):
    words = query.lower().split()
    with open(os.path.join(idx, "notes.json")) as f:
        notes = json.load(f)
    hits = []
    for note in notes:
        lines = note["body"].splitlines()
        score = sum(word in note["body"].lower() for word in words)
        if score:
            line = next((n for n, l in enumerate(lines) if any(w in l.lower() for w in words)), 0)
            snippet = f"{line + 1}: @@ -{line + 1},1 @@ (0 before, 0 after)\n{line + 2}: {lines[line]}"
            title = lines[0].lstrip("# ") if lines else note["file"]
            hits.append({"file": note["file"], "title": title, "score": score / len(words), "snippet": snippet})
    hits.sort(key=lambda hit: -hit["score"])
    return hits[:limit]


def serve(wiki, idx, exts):
    with open(os.path.join(idx, "exts.json"), "w") as f:
        json.dump(exts, f)
    if os.path.exists(os.path.join(wiki, ".slow-start")):
        time.sleep(3)
    index(wiki, idx, exts)
    for line in sys.stdin:
        request = json.loads(line)
        params = request["params"]
        result = {"content": [{"type": "text", "text": "ok"}]}
        if params["name"] == "query":
            query = params["arguments"]["searches"][0]["query"]
            if "crash" in query.split():
                sys.exit(1)
            hits = search(idx, query, params["arguments"]["limit"])
            result["structuredContent"] = {"results": hits}
        print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)


if "npm install" in command:
    for step in re.findall(r'echo "(Step .*)"', command):
        print(step, flush=True)
        time.sleep(0.3)
    os.mkdir(os.path.join(folders["/opt/qmd"], "2.9.0"))
elif "qmd mcp" in command:
    mask = re.search(r"--mask '[^']*\{([^}]*)\}'", command)
    exts = mask.group(1).split(",") if mask else ["md"]  # qmd's default mask is **/*.md
    serve(folders["/wiki"], folders["/index"], exts)
elif "qmd update" in command:
    with open(os.path.join(folders["/index"], "exts.json")) as f:
        index(folders["/wiki"], folders["/index"], json.load(f))
