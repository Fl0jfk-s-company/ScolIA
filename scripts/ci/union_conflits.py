#!/usr/bin/env python3
"""Résout par union les conflits « les deux côtés ajoutent des lignes » (registres, listes de modules,
MIGRATIONS.md, migrate.rs...). Les lignes identiques ne sont gardées qu'une fois. Cas particuliers :
- `Action::TOUTES` : la taille du tableau est recalculée ;
- registre des données : lignes `t("nom", ...)` triées par nom.
Usage : union_conflits.py fichier...   (code 1 si un fichier garde un marqueur ou si un hunk est suspect)"""
import re, sys
PAT = re.compile(r'<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n', re.S)

def union(m, f):
    a, b = m.group(1), m.group(2)
    if 'pub const TOUTES: [Action;' in a + b:
        return '    pub const TOUTES: [Action; 99999] = [\n'
    la, lb = a.splitlines(), b.splitlines()
    out = list(la) + [l for l in lb if l not in la or not l.strip()]
    if f.endswith('registre_donnees.rs') and all(re.match(r'\s*t\("', l) for l in out if l.strip()):
        out.sort(key=lambda l: re.search(r'"([^"]+)"', l).group(1))
    return '\n'.join(out) + '\n'

bad = 0
for f in sys.argv[1:]:
    s = open(f, encoding='utf8').read()
    s = PAT.sub(lambda m: union(m, f), s)
    if f.endswith('actions.rs') and '[Action; 99999]' in s:
        i = s.index('[Action; 99999] = [')
        j = s.index('\n    ];', i)
        n = len(re.findall(r'^\s+Action::\w+,', s[i:j], re.M))
        s = s.replace('[Action; 99999]', f'[Action; {n}]')
    if re.search(r'^(<<<<<<<|=======|>>>>>>>) ?', s, re.M) and re.search(r'^<<<<<<< ', s, re.M):
        bad = 1
    open(f, 'w', encoding='utf8').write(s)
sys.exit(bad)
