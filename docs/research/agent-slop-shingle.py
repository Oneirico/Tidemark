import sys,re,subprocess,itertools,os
root=sys.argv[1]
files=subprocess.run(['git','-C',root,'ls-files','*.md'],capture_output=True,text=True).stdout.split()
files=[f for f in files if not f.startswith(('openspec/changes/archive','docs/evidence','.claude/worktrees'))]
K=8;S={}
for f in files:
    try: t=open(os.path.join(root,f),encoding='utf8',errors='ignore').read().lower()
    except: continue
    w=re.findall(r"[a-z0-9]+",t)
    if len(w)<200: continue
    S[f]={hash(' '.join(w[i:i+K])) for i in range(len(w)-K)}
# containment: share of smaller doc's shingles in larger
pairs=[]
inv={}
for f,s in S.items():
    for h in s: inv.setdefault(h,[]).append(f)
from collections import Counter
c=Counter()
for h,fs in inv.items():
    if 1<len(fs)<30:
        for a,b in itertools.combinations(sorted(fs),2): c[(a,b)]+=1
for (a,b),n in c.items():
    cont=n/min(len(S[a]),len(S[b]))
    if cont>=0.3: pairs.append((cont,a,b))
pairs.sort(reverse=True)
print(len(S),'docs;',len(pairs),'pairs >=30% containment')
for p in pairs: print(f"{p[0]:.2f} {p[1]}  <->  {p[2]}")
