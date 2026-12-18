#!/usr/bin/env python3
# usage: analyzeS.py LOG [VARIANT THRESHOLD]
#   -- median over passes of per-pass best_ns, per (program, variant).
# Rejects a log with a missing/duplicate cell, a nonzero status, a missing DONE line,
# a DONE line that does not repeat the MATRIX line, or identities that changed between start
# and end.
# Where the matrix has Priv and Pub (and PrivSum and PubSum), also prints, per variant, the
# per-pass ratio r_p = best_p(Priv) / best_p(Pub), its median and range (spec 8.7). With
# VARIANT and THRESHOLD: a verdict line for that variant's median Priv/Pub, and exit status
# 1 when the median is above THRESHOLD (3 when the matrix has no Priv/Pub for it; 2 when
# THRESHOLD is not a decimal number such as 1.25).
import re, sys, statistics as st
from fractions import Fraction
if len(sys.argv) not in (2, 4): print('usage: analyzeS.py LOG [VARIANT THRESHOLD]', file=sys.stderr); sys.exit(2)
if len(sys.argv) > 3 and not re.fullmatch(r'[-+]?([0-9]+\.?[0-9]*|\.[0-9]+)', sys.argv[3]): print(f'analyzeS: THRESHOLD {sys.argv[3]} is not a decimal number such as 1.25', file=sys.stderr); sys.exit(2)
log = open(sys.argv[1]).read().splitlines()
ident = {}; cells = {}; raw = {}; matrix = None; done = False
for l in log:
    m = re.match(r'(build|end) (\S+) shell (\S+) runner (\S+)', l)
    if m:
        ident.setdefault(m.group(2), {})[m.group(1)] = (m.group(3), m.group(4)); continue
    m = re.match(r'MATRIX passes (\d+) vars (.*) progs (.*)', l)
    if m: matrix = (int(m.group(1)), m.group(2).split(), m.group(3).split()); mline = l; continue
    if l.startswith('DONE'): done = l; continue
    m = re.match(r'pass (\d+) build (\S+) prog (\S+) rc (\d+) load (\S+) :: (.*)', l)
    if m:
        k = (m.group(3), m.group(2), int(m.group(1)))
        if k in cells: sys.exit(f'REJECT duplicate cell {k}')
        b = re.search(r'best_ns ([\d.]+)', m.group(6))
        if m.group(4) != '0' or not b: sys.exit(f'REJECT cell {k}: rc {m.group(4)} line {m.group(6)!r}')
        cells[k] = float(b.group(1)); raw[k] = b.group(1)
if not matrix or not done: sys.exit('REJECT no MATRIX or DONE line')
if done != 'DONE' + mline[len('MATRIX'):]: sys.exit(f'REJECT DONE line does not repeat the MATRIX line: {done!r}')
passes, vars_, progs = matrix
for v in vars_:
    if v not in ident or ident[v].get('build') != ident[v].get('end'): sys.exit(f'REJECT identity of {v}')
shells = [ident[v]['build'][0] for v in vars_]
if len(set(shells)) != len(shells): sys.exit(f'REJECT equal shells among variants {shells}')
want = {(p, v, i) for p in progs for v in vars_ for i in range(1, passes + 1)}
if set(cells) != want: sys.exit(f'REJECT cells differ: missing {sorted(want - set(cells))[:3]} extra {sorted(set(cells) - want)[:3]}')
for v in vars_: print(f'variant {v}: shell {ident[v]["build"][0]} runner {ident[v]["build"][1]}')
print('program | ' + ' | '.join(f'{v:>10}' for v in vars_) + ' | (median of per-pass bests, ns; [min..max])')
med = {}
for p in progs:
    row = []
    for v in vars_:
        xs = [cells[(p, v, i)] for i in range(1, passes + 1)]
        med[(p, v)] = st.median(xs)
        row.append(f'{st.median(xs):7.1f} [{min(xs):.0f}..{max(xs):.0f}]')
    print(f'{p:9s} | ' + ' | '.join(row))
base = vars_[0]
for v in vars_[1:]:
    print(f'paired {v} - {base} (median over passes of per-pass difference, ns):')
    for p in progs:
        d = [cells[(p, v, i)] - cells[(p, base, i)] for i in range(1, passes + 1)]
        print(f'  {p:9s} {st.median(d):8.1f} [{min(d):.1f}..{max(d):.1f}]')
ratio_med = {}
for num, den in (('Priv', 'Pub'), ('PrivSum', 'PubSum')):
    if num not in progs or den not in progs: continue
    for v in vars_:
        rs = [cells[(num, v, i)] / cells[(den, v, i)] for i in range(1, passes + 1)]
        ratio_med[(num, v)] = st.median(rs)
        print(f'ratio {num}/{den} {v}: per pass ' + ' '.join(f'{r:.3f}' for r in rs)
              + f' | median {st.median(rs):.3f} range [{min(rs):.3f}..{max(rs):.3f}] over {passes} passes')
print(f'OK: {len(cells)} cells')
if len(sys.argv) > 2:
    v, thr = sys.argv[2], Fraction(sys.argv[3])
    if ('Priv', v) not in ratio_med: print(f'VERDICT: no Priv/Pub ratio for variant {v}'); sys.exit(3)
    # Exact, from the recorded decimals: a float ratio can land just above an equal threshold.
    m = st.median([Fraction(raw[('Priv', v, i)]) / Fraction(raw[('Pub', v, i)]) for i in range(1, passes + 1)])
    above = m > thr
    print(f'VERDICT: variant {v} median Priv/Pub {float(m):.3f} is {"ABOVE" if above else "not above"} the threshold {sys.argv[3]}: {"STOP" if above else "pass"}')
    sys.exit(1 if above else 0)
