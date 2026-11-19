"""GenExpr (gen~ codebox) checks and an offline simulator.

    issues = lint(code)                    # rules gen~ enforces only at load time in Live
    sim = Simulator(code, samplerate=16000)
    sim.set("thresh", -30)                 # a Param
    outs = sim.run([in1, in2, ...])        # lists of input samples -> list of output lists

lint() catches the mistakes that make a device silent in Live with nothing but
"gen~ doesn't understand <param>" in the Max Console:
  - a function defined after a declaration or statement,
  - a gen operator name used as a variable (ln, mix, scale, step, ...),
  - any operator call (peek, noise...) inside an `else if` condition (and, with strict=True,
    peek / noise inside a ?: branch, a precaution),
  - `sr = samplerate`-style aliases of samplerate,
  - a function that uses the sample rate (mstosamps...) called with a computed argument inside an
    if / for block.

The simulator covers the GenExpr subset the devices use: functions, Param / History / Data,
if / else if / else, for loops, the C operators and the common math operators, peek / poke on
Data. Variables that aren't History start at 0 on every sample. It is meant for checking that a
device's DSP runs, stays finite and does roughly what it should, not for bit-exact output.
"""

import math
import random
import re

# gen~ operators (Max's gen_common + gen~ operator lists); none of these may name a variable.
OPERATORS = set("""
abs absdiff accum acos acosh add and asin asinh atan atan2 atanh atodb bool buffer cartopol ceil
change channels clamp clip constant cos cosh counter cycle data dbtoa dcblock degrees degtorad delay
delta dim div e elapsed eq eqp exp exp2 expr fastcos fastexp fastpow fastsin fasttan fftfullspect
ffthop fftinfo fftoffset fftsize fixdenorm fixnan float floor fold fract ftom gate gen gt gte gtep
gtp halfpi history hypot in int interp invpi isdenorm isnan latch ln ln10 ln2 log log10 log10e log2
log2e lookup lt lte ltep ltp max mc_channel mc_channelcount min mix mod mstosamps mtof mul mulequals
nearest neg neq neqp noise not or out param pass peek phasewrap phasor phi pi plusequals poke
poltocar pow radians radtodeg rate rdiv receive rmod round rsub sah sample samplerate sampstoms scale
selector send setparam sign sin sinh slide smoothstep splat sqrt sqrt1_2 sqrt2 step sub switch t60
t60time tan tanh train triangle trunc twopi vectorsize voice voicecount wave wrap xor
""".split())

CONSTANTS = {"pi": math.pi, "twopi": 2 * math.pi, "halfpi": math.pi / 2, "sqrt2": math.sqrt(2),
             "sqrt1_2": math.sqrt(0.5), "e": math.e, "ln2": math.log(2), "ln10": math.log(10),
             "invpi": 1 / math.pi}


class GenError(Exception):
    pass


class Issue:
    def __init__(self, line, msg):
        self.line, self.msg = line, msg

    def __str__(self):
        return f"line {self.line}: {self.msg}"


# ----------------------------------------------------------------------------- tokenizer

_TOKEN = re.compile(r"""
    (?P<ws>\s+) | (?P<comment>//[^\n]*|/\*.*?\*/) |
    (?P<num>(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?) |
    (?P<str>"[^"\n]*") |
    (?P<id>[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)?) |
    (?P<op>\+=|-=|\*=|/=|==|!=|<=|>=|&&|\|\||[-+*/%<>=!?:;,(){}])
""", re.S | re.X)


def tokenize(code):
    toks, line, pos = [], 1, 0
    while pos < len(code):
        m = _TOKEN.match(code, pos)
        if not m:
            raise GenError(f"line {line}: unexpected character {code[pos]!r}")
        kind = m.lastgroup
        text = m.group()
        if kind not in ("ws", "comment"):
            toks.append((kind, text, line))
        line += text.count("\n")
        pos = m.end()
    toks.append(("eof", "", line))
    return toks


# ----------------------------------------------------------------------------- parser -> AST
# Expressions: ("num", v) ("var", name) ("call", name, args) ("un", op, e) ("bin", op, a, b)
#              ("cond", c, a, b)
# Statements:  ("assign", name, op, e) ("expr", e) ("if", [(cond, body)...], else_body)
#              ("for", init_stmt, cond, step_stmt, body) ("return", e)

_BIN = [("||",), ("&&",), ("==", "!="), ("<", ">", "<=", ">="), ("+", "-"), ("*", "/", "%")]


class Parser:
    def __init__(self, code, strict=False):
        self.strict = strict
        self.toks = tokenize(code)
        self.i = 0
        self.funcs, self.decls, self.body = {}, [], []
        self.issues = []
        self.seen_decl_or_stmt = False

    def peek(self, k=0):
        return self.toks[self.i + k]

    def next(self):
        t = self.toks[self.i]
        self.i += 1
        return t

    def expect(self, text):
        t = self.next()
        if t[1] != text:
            raise GenError(f"line {t[2]}: expected {text!r}, got {t[1]!r}")
        return t

    def program(self):
        while self.peek()[0] != "eof":
            kind, text, line = self.peek()
            if text in ("Param", "History", "Data", "Buffer", "Delay") and self.peek(1)[0] == "id":
                self.seen_decl_or_stmt = True
                self.decl()
            elif kind == "id" and text not in ("if", "for", "while") and self.peek(1)[1] == "(" \
                    and self._is_funcdef():
                if self.seen_decl_or_stmt:
                    self.issues.append(Issue(line, f"function {text}() is defined after a declaration or "
                                                   "statement; gen needs every function first"))
                self.funcdef()
            else:
                self.seen_decl_or_stmt = True
                self.body.append(self.statement(in_func=False))
        return self

    def _is_funcdef(self):
        depth, j = 0, self.i + 1
        while True:
            t = self.toks[j][1]
            if t == "(":
                depth += 1
            elif t == ")":
                depth -= 1
                if depth == 0:
                    return self.toks[j + 1][1] == "{"
            elif self.toks[j][0] == "eof":
                return False
            j += 1

    def decl(self):
        kind = self.next()[1]
        name = self.next()
        args = []
        if self.peek()[1] == "(":
            self.next()
            while self.peek()[1] != ")":
                args.append(self.expr())
                if self.peek()[1] == ",":
                    self.next()
            self.expect(")")
        self.expect(";")
        self._check_name(name[1], name[2])
        self.decls.append((kind, name[1], args))

    def funcdef(self):
        name = self.next()[1]
        self.expect("(")
        params = []
        while self.peek()[1] != ")":
            params.append(self.next()[1])
            if self.peek()[1] == ",":
                self.next()
        self.expect(")")
        self.funcs[name] = (params, self.block(in_func=True))

    def block(self, in_func):
        self.expect("{")
        out = []
        while self.peek()[1] != "}":
            out.append(self.statement(in_func))
        self.expect("}")
        return out

    def statement(self, in_func):
        kind, text, line = self.peek()
        if text in ("Param", "History", "Data", "Buffer", "Delay") and self.peek(1)[0] == "id":
            # A declaration inside a function: per-call-site state (lint only).
            self.decl()
            return ("expr", ("num", 0.0))
        if text == "if":
            return self.ifstmt(in_func)
        if text == "for":
            self.next()
            self.expect("(")
            init = self.simple()
            self.expect(";")
            cond = self.expr()
            self.expect(";")
            step = self.simple()
            self.expect(")")
            return ("for", init, cond, step, self.block(in_func))
        if text == "return":
            self.next()
            e = self.expr()
            while self.peek()[1] == ",":  # several return values (lint only)
                self.next()
                self.expr()
            self.expect(";")
            return ("return", e)
        if text == "{":
            return ("if", [(("num", 1), self.block(in_func))], None)
        s = self.simple()
        self.expect(";")
        return s

    def ifstmt(self, in_func):
        self.expect("if")
        self.expect("(")
        cond = self.expr()
        self.expect(")")
        branches = [(cond, self.block(in_func))]
        other = None
        while self.peek()[1] == "else":
            self.next()
            if self.peek()[1] == "if":
                line = self.next()[2]
                self.expect("(")
                c = self.expr()
                self.expect(")")
                for call in _calls(c):
                    self.issues.append(Issue(line, f"{call}() inside an `else if` condition (gen fails to "
                                                   "compile it); read it into a variable first"))
                branches.append((c, self.block(in_func)))
            else:
                other = self.block(in_func)
                break
        return ("if", branches, other)

    def simple(self):
        kind, text, line = self.peek()
        if kind == "id" and self.peek(1)[1] == ",":
            # a, b = f(...): several return values (lint only).
            names = [self.next()[1]]
            while self.peek()[1] == ",":
                self.next()
                names.append(self.next()[1])
            self.expect("=")
            e = self.expr()
            for n in names:
                self._check_name(n, line)
            return ("assign", names[0], "=", e)
        if kind == "id" and self.peek(1)[1] in ("=", "+=", "-=", "*=", "/="):
            self.next()
            op = self.next()[1]
            e = self.expr()
            self._check_name(text, line)
            if op == "=" and e == ("var", "samplerate"):
                self.issues.append(Issue(line, f"{text} = samplerate: gen hoists samplerate expressions out of "
                                               "the sample loop, where the alias is undefined; write samplerate"))
            return ("assign", text, op, e)
        return ("expr", self.expr())

    def _check_name(self, name, line):
        if name in OPERATORS:
            self.issues.append(Issue(line, f"'{name}' is a gen operator and can't be used as a variable"))

    def expr(self):
        c = self.binary(0)
        if self.peek()[1] == "?":
            line = self.next()[2]
            a = self.expr()
            self.expect(":")
            b = self.expr()
            for call in (_calls(a) + _calls(b)) if self.strict else []:
                if call in ("peek", "noise"):
                    self.issues.append(Issue(line, f"{call}() inside a ?: branch; compute it before the ?:"))
            return ("cond", c, a, b)
        return c

    def binary(self, level):
        if level == len(_BIN):
            return self.unary()
        a = self.binary(level + 1)
        while self.peek()[1] in _BIN[level]:
            op = self.next()[1]
            a = ("bin", op, a, self.binary(level + 1))
        return a

    def unary(self):
        t = self.peek()[1]
        if t in ("-", "!", "+"):
            self.next()
            return ("un", t, self.unary())
        return self.primary()

    def primary(self):
        kind, text, line = self.next()
        if kind == "num":
            return ("num", float(text))
        if kind == "str":
            return ("str", text[1:-1])
        if text == "(":
            e = self.expr()
            self.expect(")")
            return e
        if kind == "id":
            if self.peek()[1] == "(":
                self.next()
                args = []
                while self.peek()[1] != ")":
                    args.append(self.expr())
                    if self.peek()[1] == ",":
                        self.next()
                self.expect(")")
                return ("call", text, args, line)
            return ("var", text)
        raise GenError(f"line {line}: unexpected {text!r}")


def _calls(e):
    out = []
    if e[0] == "call":
        out.append(e[1])
        for a in e[2]:
            out += _calls(a)
    elif e[0] == "un":
        out += _calls(e[2])
    elif e[0] == "bin":
        out += _calls(e[2]) + _calls(e[3])
    elif e[0] == "cond":
        out += _calls(e[1]) + _calls(e[2]) + _calls(e[3])
    return out


def lint(code, strict=False):
    """Problems that only show up when gen~ compiles the code in Max (see the module doc).
    strict adds the precautionary rule (no peek / noise in a ?: branch), which devices that work in
    Live do break."""
    p = Parser(code, strict)
    try:
        p.program()
    except GenError as e:
        return [Issue(0, f"cannot parse: {e}")]
    return p.issues + _rate_calls_in_blocks(p) + _block_scope(p)


def _block_scope(p):
    """gen~ scopes a variable to the block where it is first assigned: using it after that block
    fails with "variable x is not defined" (Spectral Mirror Maze's gm_mv, set in every branch of an
    if / else and read after it, 2026-10-28). Assign it before the block instead."""
    issues, reported = [], set()
    globals_ = {name for _, name, _ in p.decls} | set(CONSTANTS) | {"samplerate"}

    def check(stmts, params, where):
        assigned = set()
        _assigned(stmts, assigned)
        assigned -= globals_ | set(params)

        def use(e, scopes):
            if not isinstance(e, tuple):
                return
            if e[0] == "var":
                n = e[1]
                if n in assigned and not any(n in s for s in scopes) and (where, n) not in reported:
                    reported.add((where, n))
                    issues.append(Issue(0, f"{where}variable {n} is used outside the block where it is first "
                                           "assigned (gen~: 'variable is not defined'); assign it before "
                                           "the block"))
                return
            for x in e[1:]:
                if isinstance(x, tuple):
                    use(x, scopes)
                elif isinstance(x, list):
                    for a in x:
                        use(a, scopes)

        def walk(body, scopes):
            for st in body:
                k = st[0]
                if k == "assign":
                    use(st[3], scopes)
                    if st[2] != "=":
                        use(("var", st[1]), scopes)
                    if not any(st[1] in s for s in scopes):
                        scopes[-1].add(st[1])
                elif k in ("expr", "return"):
                    use(st[1], scopes)
                elif k == "if":
                    for c, b in st[1]:
                        use(c, scopes)
                        walk(b, scopes + [set()])
                    if st[2]:
                        walk(st[2], scopes + [set()])
                elif k == "for":
                    walk([st[1]], scopes)
                    inner = scopes + [set()]
                    use(st[2], inner)
                    walk(st[4] + [st[3]], inner)

        walk(stmts, [set(params)])

    check(p.body, [], "")
    for name, (params, body) in p.funcs.items():
        check(body, params, f"in {name}(): ")
    return issues


_RATE_OPS = {"mstosamps", "sampstoms", "samplerate", "t60", "t60time"}


def _uses_rate(stmts, funcs, seen):
    """Does this code use the sample rate (directly or through a function it calls)?"""
    def expr(e):
        if e[0] == "var":
            return e[1] in _RATE_OPS
        if e[0] == "call":
            if e[1] in _RATE_OPS:
                return True
            if e[1] in funcs and e[1] not in seen:
                seen.add(e[1])
                if _uses_rate(funcs[e[1]][1], funcs, seen):
                    return True
            return any(expr(a) for a in e[2])
        return any(expr(x) for x in e[1:] if isinstance(x, tuple))
    for st in stmts:
        k = st[0]
        if k == "assign" and expr(st[3]):
            return True
        if k in ("expr", "return") and expr(st[1]):
            return True
        if k == "if" and (any(expr(c) or _uses_rate(b, funcs, seen) for c, b in st[1]) or
                          (st[2] and _uses_rate(st[2], funcs, seen))):
            return True
        if k == "for" and (expr(st[2]) or _uses_rate([st[1], st[3]] + st[4], funcs, seen)):
            return True
    return False


def _rate_calls_in_blocks(p):
    """gen~ hoists sample-rate expressions out of the per-sample code. A function that uses the
    sample rate, called with a non-constant argument inside an if/for block, fails to compile
    ("gen2.dsp.Model: assertion failed"; Shatter 2's kit_coef(decay * ...) inside a poke, 2026-10-26).
    Calls with constant arguments (kit_coef(10)) and calls at the top level are fine."""
    rate_funcs = {n for n in p.funcs if _uses_rate(p.funcs[n][1], p.funcs, {n})}
    issues = []

    def expr(e, depth):
        if e[0] == "call":
            if depth > 0 and e[1] in rate_funcs and not all(a[0] == "num" for a in e[2]):
                issues.append(Issue(e[3], f"{e[1]}() uses the sample rate and is called with a computed "
                                          "argument inside a block (gen~ fails with 'assertion failed'); "
                                          "call it at the top level and use the result in the block"))
            for a in e[2]:
                expr(a, depth)
        else:
            for x in e[1:]:
                if isinstance(x, tuple):
                    expr(x, depth)

    def walk(stmts, depth):
        for st in stmts:
            k = st[0]
            if k == "assign":
                expr(st[3], depth)
            elif k in ("expr", "return"):
                expr(st[1], depth)
            elif k == "if":
                for c, b in st[1]:
                    expr(c, depth)
                    walk(b, depth + 1)
                if st[2]:
                    walk(st[2], depth + 1)
            elif k == "for":
                walk([st[1], st[3]], depth)
                expr(st[2], depth)
                walk(st[4], depth + 1)

    walk(p.body, 0)
    return issues


# ----------------------------------------------------------------------------- simulator

class Data:
    def __init__(self, frames, channels):
        self.frames = int(frames)
        self.ch = [[0.0] * self.frames for _ in range(int(channels))]


def _fmod(a, b):
    return math.fmod(a, b) if b else 0.0


class Simulator:
    def __init__(self, code, samplerate=48000.0, seed=1):
        self.sr = float(samplerate)
        self.rng = random.Random(seed)
        p = Parser(code).program()
        self.params, self.hist, self.data = {}, {}, {}
        for kind, name, args in p.decls:
            vals = [self._const(a) for a in args]
            if kind == "Param":
                self.params[name] = vals[0] if vals else 0.0
            elif kind == "History":
                self.hist[name] = vals[0] if vals else 0.0
            elif kind in ("Data", "Buffer"):
                self.data[name] = Data(vals[0], vals[1] if len(vals) > 1 else 1)
        self.n_in = max([int(n) for n in re.findall(r"\bin(\d+)\b", code)] + [0])
        self.n_out = max([int(n) for n in re.findall(r"\bout(\d+)\b", code)] + [1])
        src = ["import math", "def _sample(H, P, D, ins, outs, R, _fmod, _f):"]
        self.funcs = p.funcs
        assigned = set()
        _assigned(p.body, assigned)
        locals_ = sorted(n for n in assigned if n not in self.hist and not re.fullmatch(r"out\d+", n))
        for n in locals_:
            src.append(f"    v_{n} = 0.0")
        self._emit(p.body, src, 1, locals_set=set(locals_))
        for name, (params, body) in p.funcs.items():
            fl = set()
            _assigned(body, fl)
            src.append(f"def f_{name}(H, P, D, R, _fmod, {', '.join('v_' + a for a in params)}):")
            for n in sorted(fl - set(params)):
                src.append(f"    v_{n} = 0.0")
            self._emit(body, src, 1, locals_set=fl | set(params))
            src.append("    return 0.0")
        self.source = "\n".join(src)
        ns = {}
        exec(compile(self.source, "<genexpr>", "exec"), ns)
        self._fn = ns["_sample"]
        self._ns = ns

    def _const(self, e):
        return float(eval(self._x(e, set()), {"math": math}, {"P": {}, "H": {}}))

    def set(self, name, value):
        if name not in self.params:
            raise KeyError(f"no Param {name}")
        self.params[name] = float(value)

    # -- code generation
    def _emit(self, stmts, out, ind, locals_set):
        pad = "    " * ind
        if not stmts:
            out.append(pad + "pass")
        for s in stmts:
            k = s[0]
            if k == "assign":
                _, name, op, e = s
                target = self._lv(name, locals_set)
                x = self._x(e, locals_set)
                if op == "=":
                    out.append(f"{pad}{target} = {x}")
                else:
                    out.append(f"{pad}{target} = {target} {op[0]} ({x})")
            elif k == "expr":
                out.append(f"{pad}{self._x(s[1], locals_set)}")
            elif k == "return":
                out.append(f"{pad}return {self._x(s[1], locals_set)}")
            elif k == "if":
                for j, (c, body) in enumerate(s[1]):
                    out.append(f"{pad}{'if' if j == 0 else 'elif'} {self._x(c, locals_set)}:")
                    self._emit(body, out, ind + 1, locals_set)
                if s[2] is not None:
                    out.append(f"{pad}else:")
                    self._emit(s[2], out, ind + 1, locals_set)
            elif k == "for":
                _, init, cond, step, body = s
                self._emit([init], out, ind, locals_set)
                out.append(f"{pad}while {self._x(cond, locals_set)}:")
                self._emit(body + [step], out, ind + 1, locals_set)

    def _lv(self, name, locals_set):
        m = re.fullmatch(r"out(\d+)", name)
        if m:
            return f"outs[{int(m.group(1)) - 1}]"
        if name in self.hist:
            return f"H[{name!r}]"
        return f"v_{name}"

    def _x(self, e, locals_set):
        k = e[0]
        if k == "num":
            return repr(e[1])
        if k == "var":
            n = e[1]
            m = re.fullmatch(r"in(\d+)", n)
            if m:
                return f"ins[{int(m.group(1)) - 1}]"
            if n in locals_set:
                return f"v_{n}"
            if n in getattr(self, "hist", {}):
                return f"H[{n!r}]"
            if n in getattr(self, "params", {}):
                return f"P[{n!r}]"
            if n == "samplerate":
                return repr(getattr(self, "sr", 48000.0))
            if n in CONSTANTS:
                return repr(CONSTANTS[n])
            if n in getattr(self, "data", {}):
                return f"D[{n!r}]"
            return f"v_{n}"
        if k == "un":
            x = self._x(e[2], locals_set)
            return f"(-{x})" if e[1] == "-" else f"(not {x})" if e[1] == "!" else x
        if k == "bin":
            a, b = self._x(e[2], locals_set), self._x(e[3], locals_set)
            op = e[1]
            if op == "&&":
                return f"(1.0 if ({a}) and ({b}) else 0.0)"
            if op == "||":
                return f"(1.0 if ({a}) or ({b}) else 0.0)"
            if op == "%":
                return f"_fmod({a}, {b})"
            if op in ("==", "!=", "<", ">", "<=", ">="):
                return f"(1.0 if ({a}) {op} ({b}) else 0.0)"
            if op == "/":
                return f"_f.div({a}, {b})"
            return f"({a} {op} {b})"
        if k == "cond":
            return f"(({self._x(e[2], locals_set)}) if ({self._x(e[1], locals_set)}) else ({self._x(e[3], locals_set)}))"
        if k == "call":
            name, args = e[1], [self._x(a, locals_set) for a in e[2]]
            if name in ("peek", "poke"):
                return f"_f.{name}({', '.join(args)})"
            if name in getattr(self, "funcs", {}):
                return f"f_{name}(H, P, D, R, _fmod, {', '.join(args)})"
            return f"_f.{name}({', '.join(args)})"
        raise GenError(f"cannot translate {e}")

    # -- running
    def run(self, inputs, n=None):
        """inputs: one list of samples per gen inlet (in1, in2, ...). Returns one list per outlet."""
        n = n if n is not None else len(inputs[0])
        f = _Ops(self)
        self._ns.update({k: v for k, v in self._ns.items()})
        g = self._fn.__globals__
        for name in self.funcs:
            g[f"f_{name}"] = self._ns[f"f_{name}"]
        g["_f"] = f
        outs_all = [[0.0] * n for _ in range(self.n_out)]
        ins = [0.0] * max(self.n_in, 1)
        outs = [0.0] * self.n_out
        for t in range(n):
            for j in range(self.n_in):
                ins[j] = inputs[j][t] if j < len(inputs) else 0.0
            for j in range(self.n_out):
                outs[j] = 0.0
            self._fn(self.hist, self.params, self.data, ins, outs, self.rng, _fmod, f)
            for j in range(self.n_out):
                outs_all[j][t] = outs[j]
        return outs_all


def _assigned(stmts, acc):
    for s in stmts:
        if s[0] == "assign":
            acc.add(s[1])
        elif s[0] == "if":
            for _, body in s[1]:
                _assigned(body, acc)
            if s[2]:
                _assigned(s[2], acc)
        elif s[0] == "for":
            _assigned([s[1], s[3]], acc)
            _assigned(s[4], acc)


class _Ops:
    """gen operators, as Python (float semantics: comparisons give 1.0/0.0)."""

    def __init__(self, sim):
        self.sim = sim
        self.sr = sim.sr
        self.rng = sim.rng

    def div(self, a, b):
        return a / b if b else 0.0

    def peek(self, d, i, ch=0.0):
        i = int(math.floor(i))
        ch = int(ch)
        if 0 <= i < d.frames and 0 <= ch < len(d.ch):
            return d.ch[ch][i]
        return 0.0

    def poke(self, d, v, i, ch=0.0):
        i = int(math.floor(i))
        ch = int(ch)
        if 0 <= i < d.frames and 0 <= ch < len(d.ch):
            if not math.isfinite(v):
                raise FloatingPointError(f"non-finite value {v} written to Data")
            d.ch[ch][i] = float(v)
        return 0.0

    def noise(self):
        return self.rng.uniform(-1.0, 1.0)

    def mstosamps(self, ms):
        return ms * self.sr / 1000.0

    def sampstoms(self, s):
        return s * 1000.0 / self.sr

    def atodb(self, a):
        return 20 * math.log10(a) if a > 0 else -999.0

    def dbtoa(self, db):
        return 10 ** (db / 20)

    def clamp(self, x, lo, hi):
        return min(max(x, lo), hi)

    def max(self, a, b):
        return a if a > b else b

    def min(self, a, b):
        return a if a < b else b

    def mix(self, a, b, t=0.5):
        return a + (b - a) * t

    def floor(self, x):
        return float(math.floor(x))

    def ceil(self, x):
        return float(math.ceil(x))

    def round(self, x):
        return float(math.floor(x + 0.5))

    def abs(self, x):
        return abs(x)

    def pow(self, a, b):
        try:
            return float(a ** b) if a >= 0 or float(b).is_integer() else 0.0
        except OverflowError:
            return float("inf")

    def exp(self, x):
        return math.exp(min(x, 700))

    def sqrt(self, x):
        return math.sqrt(x) if x > 0 else 0.0

    def tanh(self, x):
        return math.tanh(x)

    def sin(self, x):
        return math.sin(x)

    def cos(self, x):
        return math.cos(x)

    def tan(self, x):
        return math.tan(x)

    def log(self, x):
        return math.log(x) if x > 0 else -999.0

    def log2(self, x):
        return math.log2(x) if x > 0 else -999.0

    def atan2(self, y, x):
        return math.atan2(y, x)

    def fract(self, x):
        return x - math.floor(x)

    def wrap(self, x, lo=0.0, hi=1.0):
        r = hi - lo
        return lo + (x - lo) % r if r else lo

    def sign(self, x):
        return (x > 0) - (x < 0)

    def isnan(self, x):
        return 1.0 if x != x else 0.0
