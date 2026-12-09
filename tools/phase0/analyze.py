import sys, zipfile, struct, collections, json

JAR = sys.argv[1]
ENTRY = sys.argv[2:]

z = zipfile.ZipFile(JAR)
names = {n[:-6]: n for n in z.namelist() if n.endswith(".class")}


def parse(data):
    """Return (this, super, interfaces, class_refs, method_refs, field_refs)."""
    p = 8
    n = struct.unpack(">H", data[p:p + 2])[0]; p += 2
    cp = [None] * n
    i = 1
    while i < n:
        t = data[p]; p += 1
        if t == 1:
            l = struct.unpack(">H", data[p:p + 2])[0]; p += 2
            cp[i] = ("utf8", data[p:p + l].decode("utf-8", "replace")); p += l
        elif t in (3, 4):
            p += 4
        elif t in (5, 6):
            p += 8; i += 1
        elif t == 7:
            cp[i] = ("class", struct.unpack(">H", data[p:p + 2])[0]); p += 2
        elif t == 8 or t == 16 or t == 19 or t == 20:
            p += 2
        elif t in (9, 10, 11):
            cp[i] = ("ref", t, *struct.unpack(">HH", data[p:p + 4])); p += 4
        elif t == 12:
            cp[i] = ("nat", *struct.unpack(">HH", data[p:p + 4])); p += 4
        elif t == 15:
            p += 3
        elif t in (17, 18):
            p += 4
        else:
            raise ValueError("cp tag %d" % t)
        i += 1
    def u(ix): return cp[ix][1]
    def cname(ix): return u(cp[ix][1])
    p += 2
    this = cname(struct.unpack(">H", data[p:p + 2])[0]); p += 2
    sup = struct.unpack(">H", data[p:p + 2])[0]; p += 2
    sup = cname(sup) if sup else None
    ic = struct.unpack(">H", data[p:p + 2])[0]; p += 2
    ifs = []
    for _ in range(ic):
        ifs.append(cname(struct.unpack(">H", data[p:p + 2])[0])); p += 2
    classes = set()
    for e in cp:
        if e and e[0] == "class":
            nm = u(e[1])
            if nm.startswith("["):
                # array descriptor: extract class name
                if "L" in nm:
                    nm = nm[nm.index("L") + 1:-1]
                else:
                    continue
            classes.add(nm)
    mrefs = set()
    for e in cp:
        if e and e[0] == "ref" and e[1] in (10, 11):
            cl = cname(e[2]); nt = cp[e[3]]
            mrefs.add((cl, u(nt[1]), u(nt[2])))
    return this, sup, ifs, classes, mrefs


def group(name):
    for pre in ("java/", "javax/", "jdk/", "sun/"):
        if name.startswith(pre):
            return "JDK:" + "/".join(name.split("/")[:2])
    parts = name.split("/")
    return "/".join(parts[:3 if parts[0] in ("com", "org", "it", "io", "net") else 2])


seen = set(); queue = list(ENTRY); external = collections.Counter()
ext_classes = collections.defaultdict(set)
jdk_methods = collections.Counter()
while queue:
    c = queue.pop()
    if c in seen:
        continue
    seen.add(c)
    if c not in names:
        continue
    this, sup, ifs, classes, mrefs = parse(z.read(names[c]))
    for k in classes:
        if k in names:
            if k not in seen:
                queue.append(k)
    for k in classes:
        if k not in names:
            ext_classes[group(k)].add(k)
    for (cl, m, d) in mrefs:
        if cl not in names and (cl.startswith("java/") or cl.startswith("javax/") or cl.startswith("jdk/") or cl.startswith("sun/")):
            jdk_methods[(cl, m)] += 1

inside = [c for c in seen if c in names]
print("entry:", ENTRY)
print("reachable classes inside the jar:", len(inside), "of", len(names))
by = collections.Counter(group(c) for c in inside)
print("\nreachable by package (top 15):")
for k, v in by.most_common(15): print("  %5d  %s" % (v, k))
print("\nOUTSIDE the jar (class counts referenced, by library/package):")
for k, v in sorted(ext_classes.items(), key=lambda kv: -len(kv[1]))[:30]:
    print("  %5d  %s" % (len(v), k))
jdkcls = {c for g, s in ext_classes.items() if g.startswith("JDK:") for c in s}
print("\ndistinct JDK classes:", len(jdkcls), " distinct JDK methods called:", len(jdk_methods))
json.dump({"inside": sorted(inside), "ext": {k: sorted(v) for k, v in ext_classes.items()},
           "jdk_methods": sorted("%s.%s" % k for k in jdk_methods)}, open("report.json", "w"))
