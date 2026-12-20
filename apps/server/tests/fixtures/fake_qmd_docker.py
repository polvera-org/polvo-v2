#!/usr/bin/env python3
"""Stands in for docker in the wiki search tests: builds nothing, and runs a qmd that finds
notes holding any word of the query. A query with the word "crash" makes this qmd exit.
Containers are files in $HOME/containers that say which wiki and index they use."""
import json, os, sys, time

args = sys.argv[1:]
containers = os.path.join(os.environ["HOME"], "containers")


def index(wiki, idx):
    notes = []
    for root, _, files in os.walk(wiki):
        for name in sorted(files):
            if name.endswith(".md"):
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


def serve(name, wiki, idx):
    with open(os.path.join(containers, name), "w") as f:
        json.dump({"wiki": wiki, "idx": idx}, f)
    index(wiki, idx)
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


os.makedirs(containers, exist_ok=True)
if args[0] == "build":
    sys.stdin.read()
    for step in ["#1 [1/3] FROM node", "#2 [2/3] RUN npm install", "#3 [3/3] ADD model"]:
        print(step, file=sys.stderr, flush=True)
        time.sleep(0.2)
elif args[0] == "run":
    name = args[args.index("--name") + 1]
    volumes = [args[i + 1] for i, arg in enumerate(args) if arg == "-v"]
    wiki = next(v.split(":")[0] for v in volumes if v.endswith(":/wiki:ro"))
    idx = next(v.split(":")[0] for v in volumes if v.endswith(":/index"))
    serve(name, wiki, idx)
elif args[0] == "exec":
    with open(os.path.join(containers, args[1])) as f:
        container = json.load(f)
    index(container["wiki"], container["idx"])
elif args[0] == "rm":
    path = os.path.join(containers, args[-1])
    if os.path.exists(path):
        os.remove(path)
