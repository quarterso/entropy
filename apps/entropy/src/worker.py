# Runs the cells of a notebook for Entropy, in the Python that the person has. One line of JSON comes in for each cell,
# and lines of JSON go out: what was printed, the last value, pictures, the error, and the variables at the end.
import sys

# With -c, Python looks in the current folder first, and that is the folder of the notebook: a json.py that came with it
# would run here, before any cell. It goes to the end, so cells can still import the folder's own modules.
if sys.path[:1] == [""]: del sys.path[0]
import ast, base64, io, json, os, time, traceback
sys.path.append("")

_to = os.fdopen(os.dup(1), "w", encoding="utf-8")
os.dup2(2, 1)  # What programs print by themselves must not come between the lines.
os.environ.setdefault("MPLBACKEND", "Agg")


def _say(**k):
    _to.write(json.dumps(k) + "\n")
    _to.flush()


class _Print(io.TextIOBase):
    def __init__(self, kind):
        self.kind = kind

    def writable(self):
        return True

    def write(self, s):
        if s:
            _say(**{self.kind: s})
        return len(s)


def _short(v, most=120):
    try:
        s = repr(v)
    except Exception as e:
        s = "<%s>" % e
    return s if len(s) <= most else s[:most] + "…"


def _table(v):
    # Tables of pandas and of polars, the first 200 rows, without naming either library.
    if hasattr(v, "to_pandas") and type(v).__module__.startswith("polars"):
        head = v.head(200)
        return {"columns": [str(c) for c in v.columns], "rows": [[str(x) for x in r] for r in head.rows()], "all": len(v)}
    if type(v).__module__.startswith("pandas"):
        d = v.to_frame() if hasattr(v, "to_frame") and not hasattr(v, "columns") else v
        if hasattr(d, "columns"):
            head = d.head(200)
            return {"columns": [str(d.index.name or "")] + [str(c) for c in d.columns], "rows": [[str(i)] + ["" if no else str(x) for x, no in zip(r, gone)] for i, r, gone in zip(head.index, head.itertuples(index=False), head.isna().itertuples(index=False))], "all": len(d)}
    return None


def _variables(space):
    out = []
    for k, v in list(space.items()):
        if k.startswith("_") or type(v).__name__ in ("module", "function", "type", "builtin_function_or_method"):
            continue
        size = getattr(v, "shape", None)
        size = " × ".join(str(x) for x in size) if isinstance(size, tuple) else (str(len(v)) if hasattr(v, "__len__") and not isinstance(v, str) else "")
        out.append({"name": k, "type": type(v).__name__, "size": size, "value": _short(v, 60).replace("\n", " ")})
    return out[:300]


def _pictures():
    plt = sys.modules.get("matplotlib.pyplot")
    if plt is None:
        return
    for n in plt.get_fignums():
        b = io.BytesIO()
        plt.figure(n).savefig(b, format="png", dpi=130, bbox_inches="tight")
        _say(picture=base64.b64encode(b.getvalue()).decode())
    plt.close("all")


_space = {"__name__": "__main__", "__builtins__": __builtins__}
sys.stdout, sys.stderr = _Print("out"), _Print("err")
_say(ready=sys.version.split()[0], where=sys.executable)
for _line in sys.stdin:
    _ask = json.loads(_line)
    _t = time.perf_counter()
    _ok = True
    try:
        _tree = ast.parse(_ask["code"], "<cell>")
        _last = ast.Expression(_tree.body.pop().value) if _tree.body and isinstance(_tree.body[-1], ast.Expr) else None
        exec(compile(_tree, "<cell>", "exec"), _space)
        if _last is not None:
            _v = eval(compile(_last, "<cell>", "eval"), _space)
            if _v is not None:
                _space["_"] = _v
                _tab = _table(_v)
                if _tab:
                    _say(table=_tab)
                elif not type(_v).__module__.startswith("matplotlib") and not (isinstance(_v, list) and _v and type(_v[0]).__module__.startswith("matplotlib")):
                    _say(value=repr(_v)[:200000])
        _pictures()
    except SystemExit:
        pass
    except BaseException as e:
        _ok = False
        _tb = e.__traceback__
        # The frames of this program say nothing to the person.
        while _tb is not None and _tb.tb_frame.f_code.co_filename != "<cell>":
            _tb = _tb.tb_next
        _say(error="".join(traceback.format_exception(type(e), e, _tb)).strip(), line=getattr(e, "lineno", None) if isinstance(e, SyntaxError) else (traceback.extract_tb(_tb)[0].lineno if _tb else None))
    _say(done=_ask["id"], ok=_ok, seconds=round(time.perf_counter() - _t, 4), variables=_variables(_space))
