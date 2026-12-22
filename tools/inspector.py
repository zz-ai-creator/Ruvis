"""Local Ruvis Inspector. The credential is never a command-line argument."""
import argparse
import getpass
import json
import os
import socket
import sys
import time
from inspector_depth import Replica, analyze, flame, query, capture, compare, retry
from contextlib import ExitStack


class Client(ExitStack):
    def __init__(self, credential):
        super().__init__()
        port, token = credential.strip().split(":", 1)
        try:
            self.sock = self.enter_context(socket.create_connection(("127.0.0.1", int(port)), 10))
            self.reader = self.enter_context(self.sock.makefile("rb"))
            self.info = self.ask("hello", token=token)
        except BaseException:
            self.close()
            raise

    def exchange(self, request):
        data = json.dumps(request).encode() + b"\n"
        if len(data) > 4096:
            raise ValueError("request too large")
        self.sock.sendall(data)
        line = self.reader.readline()
        if not line:
            raise ConnectionError("Inspector disconnected")
        reply = json.loads(line)
        if reply["version"] != 1:
            raise RuntimeError("Unsupported reply version")
        return reply

    def ask(self, op, **fields):
        reply = self.exchange(dict(version=1, op=op, **fields))
        if "error" in reply:
            raise RuntimeError(reply["error"])
        return reply["result"]


class App:
    def __init__(self, root, client):
        import tkinter as tk
        from tkinter import ttk
        self.root, self.client = root, client
        root.title("Ruvis Inspector")
        root.geometry("990x660")
        bar = ttk.Frame(root, padding=8)
        bar.pack(fill="x")
        for label, op in [("Follow pointer", "follow"), ("Clear", "clear")]:
            ttk.Button(bar, text=label, command=lambda o=op: self.send(o)).pack(side="left")
        self.status = ttk.Label(bar, padding=6)
        self.status.pack(side="left")
        split = ttk.Panedwindow(root, orient="horizontal")
        split.pack(fill="both", expand=True)
        self.tree = ttk.Treeview(split, show="tree")
        self.tree.column("#0", width=340)
        self.tree.bind("<ButtonRelease-1>", self.select)
        self.tree.bind("<Return>", self.select)
        split.add(self.tree, weight=1)
        right = ttk.Frame(split, padding=6)
        split.add(right, weight=2)
        self.chart = tk.Canvas(right, height=110, bg="#10243b", highlightthickness=0)
        self.chart.pack(fill="x")
        self.metric = ttk.Combobox(right, state="readonly", values=(
            "pixelBytes", "textEntries", "glyphEntries", "imageBytes", "gpuBytes",
            "atlasBytes", "uploadBytes", "readbackBytes"))
        self.metric.current(0)
        self.metric.pack(fill="x", pady=5)
        self.resources = tk.Canvas(right, height=100, bg="#10243b", highlightthickness=0)
        self.resources.pack(fill="x")
        tabs = ttk.Notebook(right)
        tabs.pack(fill="both", expand=True, pady=6)
        self.replica = Replica()
        self.profile = {}
        self.frames = []
        self.after = 0
        self.views = []
        for name in ("Layout", "Events", "Frame", "Diagnostics", "Analysis"):
            box = tk.Text(tabs, width=58, height=18, wrap="word", padx=8, pady=8)
            tabs.add(box, text=name)
            self.views.append(box)
        self.flame = tk.Canvas(tabs, bg="#10243b", highlightthickness=0)
        tabs.add(self.flame, text="Slowest (µs)")
        self.version = self.shape = self.data = self.current = None
        self.poll()

    def select(self, _):
        node = self.tree.focus()
        if node:
            self.current = node
            self.send("highlight", node=node)
            self.details()

    def send(self, op, **args):
        try:
            self.client.ask(op, **args)
            self.version = None
        except (OSError, RuntimeError) as exc:
            self.status.configure(text=str(exc))

    @staticmethod
    def graph(canvas, frames, keys, factor):
        canvas.delete("all")
        width = max(canvas.winfo_width(), 2)
        series = [[f[k] for f in frames] for k in keys]
        top = max([1] + [v for line in series for v in line if v is not None])
        for i, (key, values, color) in enumerate(zip(keys, series, ("#51ddcf", "#ffbb62", "#bbacff"))):
            last = f"{values[-1]/factor:.2f}" if values and values[-1] is not None else "n/a"
            canvas.create_text(10+i*160, 12, text=f"{key} {last}", anchor="w", fill=color)
            prev = None
            for j, value in enumerate(values):
                if value is None:
                    prev = None
                    continue
                point = (4+j*(width-8)/max(1, len(values)-1), 92-60*value/top)
                if prev:
                    canvas.create_line(*prev, *point, fill=color, width=2)
                prev = point

    def details(self):
        d = self.data
        if not d:
            return
        node = self.current
        layout = dict(node=self.nodes.get(node), draw=self.draw.get(node), flags=self.flags.get(node, []))
        events = {k: d[k] for k in ("focus", "hover", "capture", "pointerCaptures")}
        events["recentFirst"] = d["liveEvents"][::-1]
        frame = {k: d[k] for k in ("size", "scale", "frame", "resources", "damage")}
        for box, value in zip(self.views, (layout, events, frame, [d["notices"], d["diagnostics"]], self.profile)):
            pos = box.yview()[0]
            box.configure(state="normal")
            box.delete("1.0", "end")
            box.insert("end", json.dumps(value, indent=2))
            box.configure(state="disabled")
            box.yview_moveto(pos)

    def refresh(self, data):
        self.data = data
        self.draw = {n["id"]: n for n in data["draw"]}
        self.nodes = {n["id"]: n for n in data["nodes"]}
        self.flags = {}
        for issue in data["diagnostics"]:
            self.flags.setdefault(issue["node"], []).append(issue["code"])
        shape = [(k, n["parent"] or "", "  ".join([n["role"] or n["kind"], k, *self.flags.get(k, [])]))
                 for k, n in self.nodes.items()]
        if self.shape != shape:
            self.tree.delete(*self.tree.get_children())
            for k, parent, label in shape:
                self.tree.insert(parent, "end", iid=k, text=label, open=True)
            self.shape = shape
        if self.current not in self.nodes:
            self.current = None
        self.current = data["selection"] or self.current
        if self.current in self.nodes:
            self.tree.selection_set(self.current)
            self.tree.see(self.current)
        self.details()

    def poll(self):
        try:
            depth = self.client.info.get("depth") == 1
            t = self.client.ask("timeline", after=self.after) if depth else self.client.ask("timeline")
            self.after = t["serial"]
            self.frames = (self.frames+t["frames"])[-self.client.info["history"]:] if depth else t["frames"]
            frames = self.frames
            recent = [f["us"] for f in frames if t["nowUs"] - f["us"] <= 1000000]
            fps = (len(recent)-1)*1e6/max(1, recent[-1]-recent[0]) if len(recent)>1 else 0
            self.status.configure(text=f'{fps:.1f} FPS    ·    {len(frames)} frames    ·    times in ms')
            self.graph(self.chart, frames, ["layout", "paint", "present"], 1000)
            self.graph(self.resources, frames, [self.metric.get()], 1)
            version = (t["serial"], t["eventSerial"], t.get("metadataSerial"))
            if depth:
                worst = max(frames, key=lambda f: f["present"] or 0, default=None)
                flame(self.flame, worst)
            if version != self.version:
                if depth:
                    self.profile = analyze(frames)
                    self.profile["slowestFrame"] = worst
                self.refresh(self.replica.read(self.client) if depth else self.client.ask("snapshot"))
                self.version = version
        except (OSError, RuntimeError) as exc:
            self.status.configure(text=str(exc))
            if str(exc) != "pending":
                return
        self.root.after(300, self.poll)


def automate(client, args):
    if args.op == "capture":
        from PIL import Image
        image, info = capture(client, args.node)
        scale = format(info["scale"], "g")
        def path(pattern):
            return pattern.replace("{scale}", scale)
        if args.reference:
            if args.output and os.path.normcase(os.path.realpath(path(args.reference))) == os.path.normcase(os.path.realpath(path(args.output))):
                raise ValueError("refusing to overwrite baseline")
            with Image.open(path(args.reference)) as ref:
                info["comparison"] = compare(image, ref)
        if args.output:
            with open(path(args.output), "xb") as out:
                image.save(out, format="PNG")
        print(json.dumps(info))
        return info.get("comparison", {}).get("exact", True)
    if args.op == "report":
        time.sleep(args.seconds)
        if client.info.get("depth") != 1:
            raise RuntimeError("inspector-depth unavailable")
        frames = client.ask("timeline")["frames"]
        result = analyze(frames, args.budget)
        result["frames"] = frames
        result["diagnostics"] = retry(client, "snapshot")["diagnostics"]
        print(json.dumps(result))
        return True
    matches = query(retry(client, "snapshot"), json.loads(args.where))
    passed = args.count is None or len(matches) == args.count
    print(json.dumps(dict(count=len(matches), matches=matches, passed=passed)))
    return passed


def sessions():
    # No credentials appear in responses. Each name owns its own delta revision.
    with ExitStack() as stack:
        specs = json.loads(os.environ["RUVIS_INSPECTORS"])
        clients = {name: stack.enter_context(Client(secret)) for name, secret in specs.items()}
        for line in sys.stdin:
            req = json.loads(line)
            name = req.pop("window")
            if name not in clients:
                reply = dict(version=1, error="unknownWindow")
            else:
                reply = clients[name].exchange(req)
            print(json.dumps(dict(window=name, **reply)), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("op", nargs="?", default="window",
                        choices=["window", "stream", "snapshot", "pick", "timeline",
                                 "query", "assert", "capture", "sessions", "report"])
    parser.add_argument("--where", default="{}")
    parser.add_argument("--count", type=int)
    parser.add_argument("--seconds", type=float, default=1.)
    parser.add_argument("--budget", type=int, default=16667)
    parser.add_argument("--node")
    parser.add_argument("--reference")
    parser.add_argument("--output")
    parser.add_argument("point", type=int, nargs="*")
    args = parser.parse_args()
    if len(args.point) != (2 if args.op == "pick" else 0):
        parser.error("only pick takes coordinates (x y)")
    if args.op == "sessions":
        return sessions()
    if args.op == "assert" and args.count is None:
        parser.error("assert requires --count")
    if args.op == "report" and not (0 <= args.seconds <= 6 and args.budget > 0):
        parser.error("expected 0..6 seconds and positive microsecond budget")
    if args.op == "capture" and not (args.output or args.reference):
        parser.error("capture requires --output or --reference")
    if args.output and args.reference and os.path.realpath(args.output) == os.path.realpath(args.reference):
        parser.error("use a separate output image")
    credential = os.getenv("RUVIS_INSPECTOR") or (
        getpass.getpass("PORT:TOKEN ") if sys.stdin.isatty() else sys.stdin.readline())
    with Client(credential) as client:
        if args.op == "window":
            import tkinter as tk
            root = tk.Tk()
            App(root, client)
            root.mainloop()
        elif args.op in ("query", "assert", "report", "capture"):
            if not automate(client, args):
                raise SystemExit(1)
        elif args.op == "stream":
            for line in sys.stdin:
                print(json.dumps(client.exchange(json.loads(line))), flush=True)
        else:
            print(json.dumps(client.ask(args.op, **dict(zip(("x", "y"), args.point)))))


if __name__ == "__main__":
    main()
