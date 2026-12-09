//! Hand-written Rust versions of the few Java standard-library (and library) calls the
//! startup code makes. Everything not listed here is counted as "unresolved".

use crate::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const LISTS: [&str; 18] = [
    "java/util/stream/Stream", "java/util/stream/IntStream", "java/util/stream/LongStream", "java/util/SequencedCollection",
    "java/util/List", "java/util/ArrayList", "java/util/LinkedList", "java/util/Collection",
    "java/util/Set", "java/util/HashSet", "java/util/LinkedHashSet", "java/util/TreeSet",
    "com/google/common/collect/ImmutableList", "com/google/common/collect/ImmutableSet",
    "com/google/common/collect/Lists", "com/google/common/collect/Sets",
    "com/google/common/collect/ImmutableList$Builder", "com/google/common/collect/ImmutableSet$Builder",
];
const MAPS: [&str; 15] = [
    "com/google/common/collect/ImmutableSortedMap", "com/google/common/collect/ImmutableSortedMap$Builder",
    "java/util/concurrent/ConcurrentMap",
    "java/util/Map", "java/util/HashMap", "java/util/LinkedHashMap", "java/util/TreeMap",
    "java/util/EnumMap", "java/util/IdentityHashMap", "com/google/common/collect/ImmutableMap",
    "com/google/common/collect/Maps", "com/google/common/collect/ImmutableMap$Builder",
    "java/util/concurrent/ConcurrentHashMap", "java/util/SequencedMap", "java/util/SortedMap",
];

fn ok(v: Value) -> Option<Res> {
    Some(Ok(v))
}
fn bool_v(b: bool) -> Value {
    Value::Int(b as i32)
}
fn list_of(v: Vec<Value>) -> Value {
    new_ref(Obj::List(RefCell::new(v)))
}

impl Vm {
    pub fn new_object(&mut self, class: &str) -> Value {
        if LISTS.contains(&class) {
            return list_of(vec![]);
        }
        if MAPS.contains(&class) {
            return new_ref(Obj::Map(RefCell::new(JMap::default())));
        }
        match class {
            "java/lang/StringBuilder" | "java/lang/StringBuffer" => new_ref(Obj::Sb(RefCell::new(String::new()))),
            "java/io/InputStreamReader" | "java/io/BufferedReader" | "java/io/StringReader" | "java/io/Reader" => new_ref(Obj::Rd(RefCell::new((vec![], 0)))),
            "java/io/ByteArrayInputStream" | "java/io/BufferedInputStream" => new_ref(Obj::In(RefCell::new((vec![], 0)))),
            _ => new_ref(Obj::Inst { class: class.to_string(), fields: RefCell::new(HashMap::new()) }),
        }
    }

    pub fn show(&mut self, v: &Value, kind: char) -> String {
        match kind {
            'Z' => return (v.int() != 0).to_string(),
            'C' => return char::from_u32(v.int() as u32).unwrap_or('?').to_string(),
            'I' | 'B' | 'S' => return v.int().to_string(),
            'J' => return v.long().to_string(),
            'F' => return v.float().to_string(),
            'D' => return v.double().to_string(),
            _ => {}
        }
        match v {
            Value::Null => "null".into(),
            Value::Int(i) => i.to_string(),
            Value::Long(i) => i.to_string(),
            Value::Float(f) => f.to_string(),
            Value::Double(f) => f.to_string(),
            Value::Ref(o) => match &**o {
                Obj::Str(s) => s.clone(),
                Obj::Boxed(c, x) => match c.as_str() {
                    "java/lang/Boolean" => (x.int() != 0).to_string(),
                    "java/lang/Character" => char::from_u32(x.int() as u32).unwrap_or('?').to_string(),
                    _ => self.show(x, 'L'),
                },
                Obj::Sb(s) => s.borrow().clone(),
                Obj::Class(n) => format!("class {}", n.replace('/', ".")),
                Obj::Inst { class, .. } => {
                    let class = class.clone();
                    if self.find_in_chain_pub(&class, "toString", "()Ljava/lang/String;") {
                        if let Ok(r) = self.invoke(5, &class, "toString", "()Ljava/lang/String;", vec![v.clone()]) {
                            if let Some(s) = r.string() {
                                return s.to_string();
                            }
                        }
                    }
                    format!("{}@obj", class.rsplit('/').next().unwrap_or(&class))
                }
                _ => "<obj>".into(),
            },
        }
    }

    pub fn find_in_chain_pub(&mut self, class: &str, name: &str, desc: &str) -> bool {
        let mut cur = Some(class.to_string());
        while let Some(n) = cur {
            let Some(c) = self.load(&n) else { return false };
            if c.find_method(name, desc).map(|m| m.code.is_some()).unwrap_or(false) {
                return true;
            }
            cur = c.super_name.clone();
        }
        false
    }

    /// Finds a key using the hash index (new entries are hashed on first use).
    pub fn map_find(&mut self, m: &RefCell<JMap>, k: &Value) -> Option<usize> {
        let start = m.borrow().indexed;
        let len = m.borrow().e.len();
        for i in start..len {
            let key = m.borrow().e[i].0.clone();
            let h = self.jhash(&key);
            m.borrow_mut().idx.entry(h).or_default().push(i);
        }
        m.borrow_mut().indexed = len;
        let h = self.jhash(k);
        let cands = m.borrow().idx.get(&h).cloned().unwrap_or_default();
        for i in cands {
            let key = m.borrow().e[i].0.clone();
            if self.jeq(&key, k) {
                return Some(i);
            }
        }
        None
    }

    pub fn jeq(&mut self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Null, Value::Null) => true,
            (Value::Null, _) | (_, Value::Null) => false,
            (Value::Ref(x), Value::Ref(y)) => {
                if Rc::ptr_eq(x, y) {
                    return true;
                }
                match (&**x, &**y) {
                    (Obj::Str(p), Obj::Str(q)) => p == q,
                    (Obj::List(p), Obj::List(q)) => {
                        let (p, q) = (p.borrow().clone(), q.borrow().clone());
                        p.len() == q.len() && p.iter().zip(q.iter()).all(|(u, v)| self.jeq(u, v))
                    }
                    (Obj::Map(p), Obj::Map(q)) => {
                        let (pe, qlen) = (p.borrow().e.clone(), q.borrow().e.len());
                        if pe.len() != qlen { return false; }
                        for (k, v) in pe {
                            match self.map_find(q, &k) {
                                Some(i) => { let w = q.borrow().e[i].1.clone(); if !self.jeq(&v, &w) { return false; } }
                                None => return false,
                            }
                        }
                        true
                    }
                    (Obj::Boxed(c1, p), Obj::Boxed(c2, q)) => c1 == c2 && (p.double() == q.double()) && p.long() == q.long(),
                    (Obj::Inst { class: c1, fields: f1 }, Obj::Inst { class: c2, fields: f2 }) if c1 == c2 => {
                        let c1 = c1.clone();
                        if self.find_in_chain_pub(&c1, "equals", "(Ljava/lang/Object;)Z") {
                            return self
                                .invoke(5, &c1, "equals", "(Ljava/lang/Object;)Z", vec![a.clone(), b.clone()])
                                .map(|v| v.int() != 0)
                                .unwrap_or(false);
                        }
                        let is_record = self.load(&c1).and_then(|c| c.super_name.clone()).as_deref() == Some("java/lang/Record");
                        if !is_record {
                            return false;
                        }
                        let ks: Vec<(String, Value)> = f1.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                        let f2 = f2.borrow().clone();
                        ks.iter().all(|(k, v)| match f2.get(k) {
                            Some(w) => self.jeq(v, w),
                            None => false,
                        })
                    }
                    _ => false,
                }
            }
            (x, y) => x.long() == y.long() && x.double() == y.double(),
        }
    }

    pub fn jhash(&mut self, v: &Value) -> i32 {
        match v {
            Value::Null => 0,
            Value::Ref(o) => match &**o {
                Obj::Str(s) => s.chars().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32)),
                Obj::Boxed(_, x) => x.long() as i32,
                Obj::List(l) => {
                    let items = l.borrow().clone();
                    let mut h = 1i32;
                    for it in items { h = h.wrapping_mul(31).wrapping_add(self.jhash(&it)); }
                    h
                }
                Obj::Map(m) => {
                    let items = m.borrow().e.clone();
                    let mut h = 0i32;
                    for (k, v) in items { h = h.wrapping_add(self.jhash(&k) ^ self.jhash(&v)); }
                    h
                }
                Obj::Inst { class, .. } => {
                    let class = class.clone();
                    if self.find_in_chain_pub(&class, "hashCode", "()I") {
                        return self.invoke(5, &class, "hashCode", "()I", vec![v.clone()]).map(|r| r.int()).unwrap_or(0);
                    }
                    Rc::as_ptr(o) as *const u8 as usize as i32
                }
                _ => Rc::as_ptr(o) as *const u8 as usize as i32,
            },
            x => x.long() as i32,
        }
    }

    pub fn record_op(&mut self, name: &str, names: &str, caps: &[Value]) -> Value {
        let ks: Vec<&str> = names.split(';').filter(|s| !s.is_empty()).collect();
        let get = |v: &Value, k: &str| -> Value {
            match v.obj().map(|o| &**o) {
                Some(Obj::Inst { fields, .. }) => fields.borrow().get(k).cloned().unwrap_or(Value::Null),
                _ => Value::Null,
            }
        };
        match name {
            "equals" => {
                if caps[1].is_null() || self.class_of(&caps[0]) != self.class_of(&caps[1]) {
                    return bool_v(false);
                }
                for k in ks {
                    let (x, y) = (get(&caps[0], k), get(&caps[1], k));
                    if !self.jeq(&x, &y) {
                        return bool_v(false);
                    }
                }
                bool_v(true)
            }
            "hashCode" => {
                let mut h = 0i32;
                for k in ks {
                    let x = get(&caps[0], k);
                    h = h.wrapping_mul(31).wrapping_add(self.jhash(&x));
                }
                Value::Int(h)
            }
            _ => {
                let mut s = format!("{}[", self.class_of(&caps[0]).rsplit('/').next().unwrap_or(""));
                for (i, k) in ks.iter().enumerate() {
                    let x = get(&caps[0], k);
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&format!("{k}={}", self.show(&x, 'L')));
                }
                s.push(']');
                jstr(s)
            }
        }
    }

    fn list_items(&mut self, v: &Value) -> Vec<Value> {
        // A list object from library bytecode (e.g. a fastutil list): read it through size()/get(i).
        if let Some(Obj::Inst { class, .. }) = v.obj().map(|o| &**o) {
            let class = class.clone();
            let size = self.invoke(9, "java/util/Collection", "size", "()I", vec![v.clone()]).map(|r| r.int()).unwrap_or(0);
            let mut out = vec![];
            for i in 0..size {
                // Typed getters first (IntList.getInt), then the generic get.
                let r = if self.find_in_chain_pub(&class, "getInt", "(I)I") {
                    self.invoke(9, &class, "getInt", "(I)I", vec![v.clone(), Value::Int(i)])
                } else {
                    self.invoke(9, "java/util/List", "get", "(I)Ljava/lang/Object;", vec![v.clone(), Value::Int(i)])
                };
                match r {
                    Ok(x) => out.push(if matches!(x, Value::Int(_)) { box_value(x, 'I') } else { x }),
                    Err(_) => break,
                }
            }
            return out;
        }
        match v.obj().map(|o| &**o) {
            Some(Obj::List(l)) => l.borrow().clone(),
            Some(Obj::Arr { data, .. }) => data.borrow().clone(),
            Some(Obj::Map(m)) => m.borrow().e.iter().map(|(k, _)| k.clone()).collect(),
            _ => vec![],
        }
    }

    pub fn native(&mut self, class: &str, name: &str, desc: &str, a: &[Value]) -> Option<Res> {
        let (pk, _) = parse_desc(desc);
        let is_list = LISTS.contains(&class);
        let is_map = MAPS.contains(&class);
        // Readers and streams (any class name): they are the same few operations.
        if let Some(Obj::Rd(r)) = a.first().and_then(|v| v.obj()).map(|o| &**o) {
            let mut r = r.borrow_mut();
            return match name {
                "<init>" => {
                    match a.get(1).and_then(|v| v.obj()).map(|o| &**o) {
                        Some(Obj::In(i)) => { let i = i.borrow(); *r = (String::from_utf8_lossy(&i.0[i.1..]).chars().collect(), 0); }
                        Some(Obj::Rd(o)) => { let o = o.borrow(); *r = (o.0[o.1..].to_vec(), 0); }
                        Some(Obj::Str(s)) => *r = (s.chars().collect(), 0),
                        _ => {}
                    }
                    ok(Value::Null)
                }
                "read" if desc == "()I" => { let v = r.0.get(r.1).map(|c| *c as i32).unwrap_or(-1); if v >= 0 { r.1 += 1; } ok(Value::Int(v)) }
                "read" if desc == "([CII)I" => {
                    let (off, len) = (a[2].int() as usize, a[3].int() as usize);
                    let avail = r.0.len() - r.1;
                    if avail == 0 { return ok(Value::Int(-1)); }
                    let n2 = len.min(avail);
                    if let Some(Obj::Arr { data, .. }) = a[1].obj().map(|o| &**o) {
                        let mut d = data.borrow_mut();
                        for k in 0..n2 { d[off + k] = Value::Int(r.0[r.1 + k] as i32); }
                    }
                    r.1 += n2;
                    ok(Value::Int(n2 as i32))
                }
                "ready" => ok(bool_v(r.1 < r.0.len())),
                "close" => ok(Value::Null),
                _ => None,
            };
        }
        if let Some(Obj::In(r)) = a.first().and_then(|v| v.obj()).map(|o| &**o) {
            let mut r = r.borrow_mut();
            return match name {
                "<init>" => {
                    match a.get(1).and_then(|v| v.obj()).map(|o| &**o) {
                        Some(Obj::In(i)) => { let i = i.borrow(); *r = (i.0[i.1..].to_vec(), 0); }
                        Some(Obj::Arr { data, .. }) => *r = (data.borrow().iter().map(|v| v.int() as u8).collect(), 0),
                        _ => {}
                    }
                    ok(Value::Null)
                }
                "read" if desc == "()I" => { let v = r.0.get(r.1).map(|c| *c as i32).unwrap_or(-1); if v >= 0 { r.1 += 1; } ok(Value::Int(v)) }
                "read" if desc == "([BII)I" => {
                    let (off, len) = (a[2].int() as usize, a[3].int() as usize);
                    let avail = r.0.len() - r.1;
                    if avail == 0 { return ok(Value::Int(-1)); }
                    let n2 = len.min(avail);
                    if let Some(Obj::Arr { data, .. }) = a[1].obj().map(|o| &**o) {
                        let mut d = data.borrow_mut();
                        for k in 0..n2 { d[off + k] = Value::Int(r.0[r.1 + k] as i8 as i32); }
                    }
                    r.1 += n2;
                    ok(Value::Int(n2 as i32))
                }
                "available" => ok(Value::Int((r.0.len() - r.1) as i32)),
                "readAllBytes" => { let rest: Vec<Value> = r.0[r.1..].iter().map(|b| Value::Int(*b as i8 as i32)).collect(); r.1 = r.0.len(); ok(new_ref(Obj::Arr { elem: "B".into(), data: RefCell::new(rest) })) }
                "close" => ok(Value::Null),
                _ => None,
            };
        }
        // Arrays: clone / length.
        if let Some(Obj::Arr { elem, data }) = a.first().and_then(|v| v.obj()).map(|o| &**o) {
            if name == "clone" {
                return ok(new_ref(Obj::Arr { elem: elem.clone(), data: RefCell::new(data.borrow().clone()) }));
            }
        }
        match (class, name) {
            ("java/lang/Object", "<init>") | ("java/lang/Record", "<init>") => {
                if a.len() == 2 {
                    if let (Some(Obj::Inst { fields, .. }), Some(_)) = (a[0].obj().map(|o| &**o), a[1].string()) {
                        fields.borrow_mut().insert("message".into(), a[1].clone());
                    }
                }
                ok(Value::Null)
            }
            // Object's own versions are identity-based (a subclass's super.hashCode() lands here).
            ("java/lang/Object", "hashCode") | ("java/lang/Object", "equals") | ("java/lang/Object", "toString") => {
                let is_inst = matches!(a[0].obj().map(|o| &**o), Some(Obj::Inst { .. }));
                match (name, is_inst) {
                    ("hashCode", true) => ok(Value::Int(match &a[0] { Value::Ref(o) => Rc::as_ptr(o) as *const u8 as usize as i32, _ => 0 })),
                    ("equals", true) => ok(bool_v(match (&a[0], &a[1]) { (Value::Ref(x), Value::Ref(y)) => Rc::ptr_eq(x, y), _ => false })),
                    ("toString", true) => ok(jstr(format!("{}@obj", self.class_of(&a[0]).rsplit('/').next().unwrap_or("")))),
                    ("hashCode", false) => ok(Value::Int(self.jhash(&a[0]))),
                    ("equals", false) => ok(bool_v(self.jeq(&a[0], &a[1]))),
                    _ => { let s = self.show(&a[0], 'L'); ok(jstr(s)) }
                }
            }
            ("java/lang/Object", "getClass") => ok(new_ref(Obj::Class(self.class_of(&a[0])))),
            ("java/lang/Object", "getMessage") => {
                if let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) {
                    return ok(fields.borrow().get("message").cloned().unwrap_or(Value::Null));
                }
                ok(Value::Null)
            }
            ("java/lang/Enum", "<init>") => {
                if let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) {
                    fields.borrow_mut().insert("$name".into(), a[1].clone());
                    fields.borrow_mut().insert("$ordinal".into(), a[2].clone());
                }
                ok(Value::Null)
            }
            ("java/lang/Enum", "name") | ("java/lang/Enum", "toString") | ("java/lang/Enum", "ordinal") => {
                if let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) {
                    let k = if name == "ordinal" { "$ordinal" } else { "$name" };
                    return ok(fields.borrow().get(k).cloned().unwrap_or(Value::Null));
                }
                ok(Value::Null)
            }
            ("java/lang/Class", "getSimpleName") | ("java/lang/Class", "getName") => {
                if let Some(Obj::Class(n)) = a[0].obj().map(|o| &**o) {
                    let s = if name == "getName" { n.replace('/', ".") } else { n.rsplit(['/', '$']).next().unwrap_or("").to_string() };
                    return ok(jstr(s));
                }
                ok(Value::Null)
            }
            ("java/lang/System", "getSecurityManager") => ok(Value::Null),
            ("java/util/Arrays", "stream") | ("java/util/stream/Stream", "of") | ("java/util/stream/IntStream", "of") | ("java/util/stream/Stream", "empty") => {
                if name == "empty" { return ok(list_of(vec![])); }
                if name == "of" && !matches!(a.first().and_then(|v| v.obj()).map(|o| &**o), Some(Obj::Arr { .. })) { return ok(list_of(a.to_vec())); }
                ok(list_of(self.list_items(&a[0])))
            }
            ("java/util/stream/IntStream", "range") | ("java/util/stream/IntStream", "rangeClosed") => {
                let end = a[1].int() + (name == "rangeClosed") as i32;
                ok(list_of((a[0].int()..end).map(Value::Int).collect()))
            }
            ("com/google/common/collect/ImmutableSet", "toImmutableSet") | ("com/google/common/collect/ImmutableList", "toImmutableList")
            | ("com/google/common/collect/ImmutableMap", "toImmutableMap") | ("java/util/stream/Collector", "of") => {
                let kind = match (class, name) {
                    (_, "toImmutableMap") => "toMap",
                    ("java/util/stream/Collector", _) => "of",
                    _ => "toList",
                };
                let mut f = HashMap::new();
                f.insert("kind".to_string(), jstr(kind));
                for (i, v) in a.iter().enumerate() { f.insert(format!("a{i}"), v.clone()); }
                ok(new_ref(Obj::Inst { class: "$Collector".into(), fields: RefCell::new(f) }))
            }
            ("java/util/function/Function", "andThen") | ("java/util/function/BiFunction", "andThen") | ("java/util/function/Consumer", "andThen") => {
                ok(new_ref(Obj::Lambda(Lambda { iface: class.into(), sam: if class.ends_with("Consumer") { "accept".into() } else { "apply".into() }, sam_ret: 'L', kind: 6, class: "$andThen".into(), name: "x".into(), desc: "()V".into(), captured: vec![a[0].clone(), a[1].clone()] })))
            }
            ("java/util/function/Predicate", "negate") | ("java/util/function/Predicate", "and") | ("java/util/function/Predicate", "or") => {
                ok(new_ref(Obj::Lambda(Lambda { iface: class.into(), sam: "test".into(), sam_ret: 'Z', kind: 6, class: format!("$pred_{name}"), name: "x".into(), desc: "()Z".into(), captured: a.to_vec() })))
            }
            ("java/lang/ThreadLocal", "withInitial") => {
                let mut f = HashMap::new();
                f.insert("init".to_string(), a[0].clone());
                ok(new_ref(Obj::Inst { class: "java/lang/ThreadLocal".into(), fields: RefCell::new(f) }))
            }
            ("java/lang/ThreadLocal", "get") | ("java/lang/ThreadLocal", "set") | ("java/lang/ThreadLocal", "remove") => {
                let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) else { return None };
                match name {
                    "set" => { fields.borrow_mut().insert("v".into(), a[1].clone()); ok(Value::Null) }
                    "remove" => { fields.borrow_mut().remove("v"); ok(Value::Null) }
                    _ => {
                        if let Some(v) = fields.borrow().get("v").cloned() { return ok(v); }
                        let init = fields.borrow().get("init").cloned();
                        let v = match init { Some(f) => match self.callf(&f, vec![]) { Ok(v) => v, Err(e) => return Some(Err(e)) }, None => Value::Null };
                        fields.borrow_mut().insert("v".into(), v.clone());
                        ok(v)
                    }
                }
            }
            ("java/util/stream/Collectors", _) => {
                let mut f = HashMap::new();
                f.insert("kind".to_string(), jstr(name));
                for (i, v) in a.iter().enumerate() { f.insert(format!("a{i}"), v.clone()); }
                ok(new_ref(Obj::Inst { class: "$Collector".into(), fields: RefCell::new(f) }))
            }
            ("java/util/Comparator", "comparingInt") | ("java/util/Comparator", "comparing") | ("java/util/Comparator", "comparingLong") | ("java/util/Comparator", "comparingDouble") => {
                ok(new_ref(Obj::Lambda(Lambda { iface: "java/util/Comparator".into(), sam: "compare".into(), sam_ret: 'I', kind: 6, class: "$cmpKey".into(), name: "k".into(), desc: "()I".into(), captured: vec![a[0].clone()] })))
            }
            ("java/util/Comparator", "naturalOrder") | ("java/util/Comparator", "reverseOrder") => {
                ok(new_ref(Obj::Lambda(Lambda { iface: "java/util/Comparator".into(), sam: "compare".into(), sam_ret: 'I', kind: 6, class: if name == "naturalOrder" { "$cmpNat".into() } else { "$cmpRev".into() }, name: "k".into(), desc: "()I".into(), captured: vec![] })))
            }
            ("java/util/Collections", "max") | ("java/util/Collections", "min") => {
                let items = self.list_items(&a[0]);
                let mut best: Option<Value> = None;
                for it in items {
                    let better = match &best {
                        None => true,
                        Some(b) => {
                            let ord = match (it.string(), b.string()) {
                                (Some(x), Some(y)) => x.cmp(y),
                                _ => it.double().partial_cmp(&b.double()).unwrap_or(std::cmp::Ordering::Equal),
                            };
                            if name == "max" { ord == std::cmp::Ordering::Greater } else { ord == std::cmp::Ordering::Less }
                        }
                    };
                    if better { best = Some(it); }
                }
                match best { Some(b) => ok(b), None => Some(Err(self.exc("java/util/NoSuchElementException", "empty"))) }
            }
            ("java/util/Collections", "emptyMap") | ("java/util/Collections", "unmodifiableMap") | ("java/util/Collections", "synchronizedMap") => {
                if let Some(Obj::Map(m)) = a.first().and_then(|v| v.obj()).map(|o| &**o) { return ok(new_ref(Obj::Map(RefCell::new(m.borrow().clone())))); }
                ok(new_ref(Obj::Map(RefCell::new(JMap::default()))))
            }
            ("com/google/common/collect/Interners", _) => ok(new_ref(Obj::Map(RefCell::new(JMap::default())))),
            ("com/google/common/collect/MapMaker", "makeMap") => ok(new_ref(Obj::Map(RefCell::new(JMap::default())))),
            ("com/google/common/collect/MapMaker", "weakKeys") | ("com/google/common/collect/MapMaker", "weakValues")
            | ("com/google/common/collect/MapMaker", "concurrencyLevel") | ("com/google/common/collect/MapMaker", "initialCapacity") => ok(a[0].clone()),
            ("java/lang/Character", "isISOControl") => { let c = a[0].int(); ok(bool_v(c <= 0x1f || (0x7f..=0x9f).contains(&c))) }
            ("java/lang/Character", "isDigit") => ok(bool_v(char::from_u32(a[0].int() as u32).map(|c| c.is_ascii_digit()).unwrap_or(false))),
            ("java/lang/Character", "isLetter") | ("java/lang/Character", "isLetterOrDigit") => ok(bool_v(char::from_u32(a[0].int() as u32).map(|c| c.is_alphanumeric()).unwrap_or(false))),
            ("java/lang/Character", "isWhitespace") => ok(bool_v(char::from_u32(a[0].int() as u32).map(|c| c.is_whitespace()).unwrap_or(false))),
            ("java/lang/Double", "longBitsToDouble") => ok(Value::Double(f64::from_bits(a[0].long() as u64))),
            ("java/lang/Double", "doubleToRawLongBits") | ("java/lang/Double", "doubleToLongBits") => ok(Value::Long(a[0].double().to_bits() as i64)),
            ("java/lang/Float", "floatToRawIntBits") | ("java/lang/Float", "floatToIntBits") => ok(Value::Int(a[0].float().to_bits() as i32)),
            ("java/lang/Float", "intBitsToFloat") => ok(Value::Float(f32::from_bits(a[0].int() as u32))),
            ("java/lang/Long", "numberOfLeadingZeros") => ok(Value::Int(a[0].long().leading_zeros() as i32)),
            ("java/lang/Long", "numberOfTrailingZeros") => ok(Value::Int(a[0].long().trailing_zeros() as i32)),
            ("java/lang/Integer", "numberOfLeadingZeros") => ok(Value::Int(a[0].int().leading_zeros() as i32)),
            ("java/lang/Integer", "numberOfTrailingZeros") => ok(Value::Int(a[0].int().trailing_zeros() as i32)),
            ("java/lang/Integer", "bitCount") => ok(Value::Int(a[0].int().count_ones() as i32)),
            ("java/lang/Long", "bitCount") => ok(Value::Int(a[0].long().count_ones() as i32)),
            ("java/lang/Integer", "highestOneBit") => ok(Value::Int(if a[0].int() == 0 { 0 } else { 1i32.wrapping_shl(31 - a[0].int().leading_zeros()) })),
            ("java/lang/Long", "compare") => ok(Value::Int((a[0].long() > a[1].long()) as i32 - (a[0].long() < a[1].long()) as i32)),
            ("java/lang/Long", "hashCode") if pk.len() == 1 => ok(Value::Int((a[0].long() ^ (a[0].long() >> 32)) as i32)),
            ("java/util/concurrent/atomic/AtomicInteger", _) | ("java/util/concurrent/atomic/AtomicLong", _)
            | ("java/util/concurrent/atomic/AtomicBoolean", _) | ("java/util/concurrent/atomic/AtomicReference", _) => {
                let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) else { return None };
                let cur = fields.borrow().get("v").cloned().unwrap_or(if class.ends_with("Reference") { Value::Null } else if class.ends_with("Long") { Value::Long(0) } else { Value::Int(0) });
                let is_long = class.ends_with("Long");
                let add = |d: i64| if is_long { Value::Long(cur.long() + d) } else { Value::Int(cur.int() + d as i32) };
                match name {
                    "<init>" => { if let Some(v) = a.get(1) { fields.borrow_mut().insert("v".into(), v.clone()); } ok(Value::Null) }
                    "get" | "intValue" | "longValue" | "getPlain" | "getAcquire" => ok(cur),
                    "set" | "lazySet" | "setPlain" | "setRelease" => { fields.borrow_mut().insert("v".into(), a[1].clone()); ok(Value::Null) }
                    "incrementAndGet" => { let v = add(1); fields.borrow_mut().insert("v".into(), v.clone()); ok(v) }
                    "getAndIncrement" => { fields.borrow_mut().insert("v".into(), add(1)); ok(cur) }
                    "decrementAndGet" => { let v = add(-1); fields.borrow_mut().insert("v".into(), v.clone()); ok(v) }
                    "addAndGet" => { let v = add(a[1].long()); fields.borrow_mut().insert("v".into(), v.clone()); ok(v) }
                    "getAndSet" => { fields.borrow_mut().insert("v".into(), a[1].clone()); ok(cur) }
                    "compareAndSet" | "weakCompareAndSet" => {
                        let same = self.jeq(&cur, &a[1]);
                        if same { fields.borrow_mut().insert("v".into(), a[2].clone()); }
                        ok(bool_v(same))
                    }
                    _ => None,
                }
            }
            ("java/util/regex/Pattern", "compile") | ("java/util/regex/Pattern", "matches") => {
                let mut f = HashMap::new();
                f.insert("re".to_string(), a[0].clone());
                let p = new_ref(Obj::Inst { class: "java/util/regex/Pattern".into(), fields: RefCell::new(f) });
                if name == "compile" { return ok(p); }
                let re = regex::Regex::new(&format!("^(?:{})$", a[0].string().unwrap_or(""))).ok();
                let t = self.show(&a[1], 'L');
                ok(bool_v(re.map(|r| r.is_match(&t)).unwrap_or(false)))
            }
            ("java/util/regex/Pattern", "matcher") | ("java/util/regex/Pattern", "pattern") | ("java/util/regex/Pattern", "toString") => {
                let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) else { return None };
                let re = fields.borrow().get("re").cloned().unwrap_or(Value::Null);
                if name != "matcher" { return ok(re); }
                let mut f = HashMap::new();
                f.insert("re".to_string(), re);
                f.insert("in".to_string(), jstr(self.show(&a[1], 'L')));
                ok(new_ref(Obj::Inst { class: "java/util/regex/Matcher".into(), fields: RefCell::new(f) }))
            }
            ("java/util/regex/Matcher", "matches") | ("java/util/regex/Matcher", "find") | ("java/util/regex/Matcher", "lookingAt") | ("java/util/regex/Matcher", "group") | ("java/util/regex/Matcher", "replaceAll") => {
                let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) else { return None };
                let (re, inp) = {
                    let f = fields.borrow();
                    (f.get("re").and_then(|v| v.string().map(String::from)).unwrap_or_default(), f.get("in").and_then(|v| v.string().map(String::from)).unwrap_or_default())
                };
                let pat = match name { "matches" => format!("^(?:{re})$"), "lookingAt" => format!("^(?:{re})"), _ => re };
                let Ok(r) = regex::Regex::new(&pat) else { return ok(bool_v(false)) };
                match name {
                    "group" => {
                        let m = r.find(&inp);
                        ok(m.map(|m| jstr(m.as_str())).unwrap_or(Value::Null))
                    }
                    "replaceAll" => ok(jstr(r.replace_all(&inp, a[1].string().unwrap_or("")).into_owned())),
                    _ => ok(bool_v(r.is_match(&inp))),
                }
            }
            ("java/lang/Class", "getEnumConstants") => {
                let Some(Obj::Class(c)) = a[0].obj().map(|o| &**o) else { return None };
                let c = c.clone();
                if self.load(&c).is_none() { return ok(Value::Null); }
                Some(self.invoke_static(&c, "values", &format!("()[L{c};"), vec![]))
            }
            ("java/lang/Class", "isEnum") => ok(bool_v(false)),
            ("java/lang/Class", "isArray") => ok(bool_v(matches!(a[0].obj().map(|o| &**o), Some(Obj::Class(n)) if n.starts_with('[')))),
            ("java/lang/Class", "forName") => {
                let n = a[0].string().unwrap_or("").replace('.', "/");
                if self.load(&n).is_some() || n.starts_with("java/") || n.starts_with("javax/") || n.starts_with("jdk/") { ok(new_ref(Obj::Class(n))) } else { Some(Err(self.exc("java/lang/ClassNotFoundException", &n))) }
            }
            ("java/security/AccessController", "doPrivileged") => Some(self.invoke(5, "java/security/PrivilegedAction", "run", "()Ljava/lang/Object;", vec![a[0].clone()])),
            ("java/util/function/Function", "identity") | ("java/util/function/UnaryOperator", "identity") => ok(new_ref(Obj::Lambda(Lambda {
                iface: "java/util/function/Function".into(), sam: "apply".into(), sam_ret: 'L', kind: 6,
                class: "$identity".into(), name: "id".into(), desc: "(Ljava/lang/Object;)Ljava/lang/Object;".into(), captured: vec![],
            }))),
            ("java/lang/Class", "desiredAssertionStatus") => ok(bool_v(false)),
            ("java/lang/Class", "getResourceAsStream") => {
                let p = a[1].string().unwrap_or("").trim_start_matches('/').to_string();
                match self.read_entry(&p) {
                    Some(b) => ok(new_ref(Obj::In(RefCell::new((b, 0))))),
                    None => ok(Value::Null),
                }
            }
            ("java/lang/String", _) => {
                let s = a.first().and_then(|v| v.string()).unwrap_or("").to_string();
                match name {
                    "length" => ok(Value::Int(s.chars().count() as i32)),
                    "isEmpty" => ok(bool_v(s.is_empty())),
                    "charAt" => ok(Value::Int(s.chars().nth(a[1].int() as usize).map(|c| c as i32).unwrap_or(0))),
                    "equals" => ok(bool_v(self.jeq(&a[0], &a[1]))),
                    "hashCode" => ok(Value::Int(self.jhash(&a[0]))),
                    "toString" | "intern" | "strip" | "trim" => ok(a[0].clone()),
                    "concat" => ok(jstr(format!("{s}{}", a[1].string().unwrap_or("")))),
                    "toLowerCase" => ok(jstr(s.to_lowercase())),
                    "toUpperCase" => ok(jstr(s.to_uppercase())),
                    "startsWith" => ok(bool_v(s.starts_with(a[1].string().unwrap_or("")))),
                    "endsWith" => ok(bool_v(s.ends_with(a[1].string().unwrap_or("")))),
                    "contains" => {
                        let t = self.show(&a[1], 'L');
                        ok(bool_v(s.contains(&t)))
                    }
                    "replace" => {
                        let (x, y) = (self.show(&a[1], 'L'), self.show(&a[2], 'L'));
                        ok(jstr(s.replace(&x, &y)))
                    }
                    "substring" => {
                        let from = a[1].int() as usize;
                        let to = a.get(2).map(|v| v.int() as usize).unwrap_or(s.len());
                        ok(jstr(s.chars().skip(from).take(to.saturating_sub(from)).collect::<String>()))
                    }
                    "indexOf" => {
                        let t = if desc.starts_with("(I") { char::from_u32(a[1].int() as u32).unwrap_or('?').to_string() } else { self.show(&a[1], 'L') };
                        ok(Value::Int(s.find(&t).map(|i| i as i32).unwrap_or(-1)))
                    }
                    "compareTo" => ok(Value::Int(match s.as_str().cmp(a[1].string().unwrap_or("")) { std::cmp::Ordering::Less => -1, std::cmp::Ordering::Equal => 0, _ => 1 })),
                    "valueOf" | "copyValueOf" => {
                        let t = self.show(&a[0], pk.first().copied().unwrap_or('L'));
                        ok(jstr(t))
                    }
                    "toCharArray" => ok(new_ref(Obj::Arr { elem: "C".into(), data: RefCell::new(s.chars().map(|c| Value::Int(c as i32)).collect()) })),
                    "format" | "formatted" => ok(jstr(s)),
                    "equalsIgnoreCase" => ok(bool_v(s.to_lowercase() == a[1].string().unwrap_or("\u{0}").to_lowercase())),
                    "matches" => {
                        let re = regex::Regex::new(&format!("^(?:{})$", a[1].string().unwrap_or(""))).ok();
                        ok(bool_v(re.map(|r| r.is_match(&s)).unwrap_or(false)))
                    }
                    "replaceAll" => {
                        let re = regex::Regex::new(a[1].string().unwrap_or("")).ok();
                        let rep = a[2].string().unwrap_or("").replace("$", "$");
                        ok(jstr(match re { Some(r) => r.replace_all(&s, rep.as_str()).into_owned(), None => s }))
                    }
                    _ => None,
                }
            }
            ("java/lang/StringBuilder", _) | ("java/lang/StringBuffer", _) => {
                let Some(Obj::Sb(sb)) = a[0].obj().map(|o| &**o) else { return None };
                match name {
                    "<init>" => {
                        if let Some(s) = a.get(1).and_then(|v| v.string()) {
                            sb.borrow_mut().push_str(s);
                        }
                        ok(Value::Null)
                    }
                    "append" => {
                        let k = desc.as_bytes()[1] as char;
                        let t = self.show(&a[1], if k == '[' { 'L' } else { k });
                        sb.borrow_mut().push_str(&t);
                        ok(a[0].clone())
                    }
                    "toString" => ok(jstr(sb.borrow().clone())),
                    "length" => ok(Value::Int(sb.borrow().chars().count() as i32)),
                    _ => None,
                }
            }
            ("java/lang/Integer", "valueOf") | ("java/lang/Long", "valueOf") | ("java/lang/Boolean", "valueOf")
            | ("java/lang/Float", "valueOf") | ("java/lang/Double", "valueOf") | ("java/lang/Character", "valueOf")
            | ("java/lang/Short", "valueOf") | ("java/lang/Byte", "valueOf") => {
                if let Some(s) = a[0].string() {
                    let s = s.to_string();
                    let v = match class {
                        "java/lang/Integer" => Value::Int(s.parse().unwrap_or(0)),
                        "java/lang/Long" => Value::Long(s.parse().unwrap_or(0)),
                        "java/lang/Boolean" => Value::Int((s == "true") as i32),
                        "java/lang/Float" => Value::Float(s.parse().unwrap_or(0.0)),
                        _ => Value::Double(s.parse().unwrap_or(0.0)),
                    };
                    return ok(new_ref(Obj::Boxed(class.into(), v)));
                }
                ok(new_ref(Obj::Boxed(class.into(), a[0].clone())))
            }
            ("java/lang/Integer", "intValue") | ("java/lang/Boolean", "booleanValue") | ("java/lang/Character", "charValue")
            | ("java/lang/Short", "shortValue") | ("java/lang/Byte", "byteValue") | ("java/lang/Number", "intValue") => ok(Value::Int(a[0].int())),
            ("java/lang/Long", "longValue") | ("java/lang/Number", "longValue") => ok(Value::Long(a[0].long())),
            ("java/lang/Float", "floatValue") | ("java/lang/Number", "floatValue") => ok(Value::Float(a[0].float())),
            ("java/lang/Double", "doubleValue") | ("java/lang/Number", "doubleValue") => ok(Value::Double(a[0].double())),
            ("java/lang/Integer", "parseInt") => ok(Value::Int(a[0].string().and_then(|s| s.parse().ok()).unwrap_or(0))),
            ("java/lang/Integer", "compare") => ok(Value::Int((a[0].int() > a[1].int()) as i32 - (a[0].int() < a[1].int()) as i32)),
            ("java/lang/Integer", "hashCode") | ("java/lang/Integer", "toString") if pk.len() == 1 && pk[0] == 'I' => {
                if name == "hashCode" { ok(Value::Int(a[0].int())) } else { ok(jstr(a[0].int().to_string())) }
            }
            ("java/lang/Math", _) | ("java/lang/StrictMath", _) => {
                let d = |i: usize| a[i].double();
                let f = |i: usize| a[i].float();
                match (name, pk.first().copied().unwrap_or('I')) {
                    ("asin", _) => ok(Value::Double(d(0).asin())),
                    ("acos", _) => ok(Value::Double(d(0).acos())),
                    ("atan", _) => ok(Value::Double(d(0).atan())),
                    ("atan2", _) => ok(Value::Double(d(0).atan2(d(1)))),
                    ("tan", _) => ok(Value::Double(d(0).tan())),
                    ("exp", _) => ok(Value::Double(d(0).exp())),
                    ("log", _) => ok(Value::Double(d(0).ln())),
                    ("log10", _) => ok(Value::Double(d(0).log10())),
                    ("cbrt", _) => ok(Value::Double(d(0).cbrt())),
                    ("hypot", _) => ok(Value::Double(d(0).hypot(d(1)))),
                    ("signum", 'F') => ok(Value::Float(if f(0) == 0.0 { 0.0 } else { f(0).signum() })),
                    ("signum", _) => ok(Value::Double(if d(0) == 0.0 { 0.0 } else { d(0).signum() })),
                    ("toRadians", _) => ok(Value::Double(d(0).to_radians())),
                    ("toDegrees", _) => ok(Value::Double(d(0).to_degrees())),
                    ("abs", 'J') => ok(Value::Long(a[0].long().wrapping_abs())),
                    ("floorMod", 'J') => ok(Value::Long(a[0].long().rem_euclid(a[1].long().max(1)))),
                    ("floorDiv", 'J') => ok(Value::Long(a[0].long().div_euclid(a[1].long().max(1)))),
                    ("min", 'I') => ok(Value::Int(a[0].int().min(a[1].int()))),
                    ("max", 'I') => ok(Value::Int(a[0].int().max(a[1].int()))),
                    ("min", 'J') => ok(Value::Long(a[0].long().min(a[1].long()))),
                    ("max", 'J') => ok(Value::Long(a[0].long().max(a[1].long()))),
                    ("min", 'F') => ok(Value::Float(f(0).min(f(1)))),
                    ("max", 'F') => ok(Value::Float(f(0).max(f(1)))),
                    ("min", _) => ok(Value::Double(d(0).min(d(1)))),
                    ("max", _) => ok(Value::Double(d(0).max(d(1)))),
                    ("abs", 'I') => ok(Value::Int(a[0].int().wrapping_abs())),
                    ("abs", 'F') => ok(Value::Float(f(0).abs())),
                    ("abs", _) => ok(Value::Double(d(0).abs())),
                    ("floor", _) => ok(Value::Double(d(0).floor())),
                    ("ceil", _) => ok(Value::Double(d(0).ceil())),
                    ("sqrt", _) => ok(Value::Double(d(0).sqrt())),
                    ("sin", _) => ok(Value::Double(d(0).sin())),
                    ("cos", _) => ok(Value::Double(d(0).cos())),
                    ("pow", _) => ok(Value::Double(d(0).powf(d(1)))),
                    ("round", 'F') => ok(Value::Int(f(0).round() as i32)),
                    ("round", _) => ok(Value::Long(d(0).round() as i64)),
                    ("floorMod", 'I') => ok(Value::Int(a[0].int().rem_euclid(a[1].int().max(1)))),
                    ("floorDiv", 'I') => ok(Value::Int(a[0].int().div_euclid(a[1].int().max(1)))),
                    ("clamp", _) => ok(Value::Double(d(0).clamp(d(1), d(2)))),
                    _ => None,
                }
            }
            ("java/util/Objects", "requireNonNull") => {
                if a[0].is_null() {
                    return Some(Err(self.exc("java/lang/NullPointerException", "requireNonNull")));
                }
                ok(a[0].clone())
            }
            ("java/util/Objects", "requireNonNullElse") => ok(if a[0].is_null() { a[1].clone() } else { a[0].clone() }),
            ("java/util/Objects", "equals") => ok(bool_v(self.jeq(&a[0], &a[1]))),
            ("java/util/Objects", "hash") => {
                let items = self.list_items(&a[0]);
                let mut h = 1i32;
                for i in items {
                    h = h.wrapping_mul(31).wrapping_add(self.jhash(&i));
                }
                ok(Value::Int(h))
            }
            ("java/util/Objects", "hashCode") => ok(Value::Int(self.jhash(&a[0]))),
            ("java/lang/System", "identityHashCode") => ok(Value::Int(self.jhash(&a[0]))),
            ("java/lang/System", "nanoTime") | ("java/lang/System", "currentTimeMillis") => ok(Value::Long(0)),
            ("java/lang/System", "getProperty") | ("java/lang/System", "getenv") | ("java/lang/System", "lineSeparator") => ok(if name == "lineSeparator" { jstr("\n") } else { Value::Null }),
            ("java/lang/System", "arraycopy") => {
                if let (Some(Obj::Arr { data: s, .. }), Some(Obj::Arr { data: d, .. })) = (a[0].obj().map(|o| &**o), a[2].obj().map(|o| &**o)) {
                    let src: Vec<Value> = s.borrow()[a[1].int() as usize..(a[1].int() + a[4].int()) as usize].to_vec();
                    let mut dst = d.borrow_mut();
                    for (i, v) in src.into_iter().enumerate() {
                        dst[a[3].int() as usize + i] = v;
                    }
                }
                ok(Value::Null)
            }
            ("java/util/Optional", _) => match name {
                "of" | "ofNullable" => ok(new_ref(Obj::Opt(if a[0].is_null() { None } else { Some(a[0].clone()) }))),
                "empty" => ok(new_ref(Obj::Opt(None))),
                _ => {
                    let Some(Obj::Opt(o)) = a[0].obj().map(|o| &**o) else { return None };
                    match name {
                        "isPresent" => ok(bool_v(o.is_some())),
                        "isEmpty" => ok(bool_v(o.is_none())),
                        "get" | "orElseThrow" => o.clone().map(Ok).or_else(|| Some(Err(self.exc("java/util/NoSuchElementException", "empty")))),
                        "orElse" => ok(o.clone().unwrap_or(a[1].clone())),
                        "orElseGet" => match o {
                            Some(v) => ok(v.clone()),
                            None => Some(self.invoke(5, "java/util/function/Supplier", "get", "()Ljava/lang/Object;", vec![a[1].clone()])),
                        },
                        "map" => match o {
                            Some(v) => {
                                let r = self.invoke(5, "java/util/function/Function", "apply", "(Ljava/lang/Object;)Ljava/lang/Object;", vec![a[1].clone(), v.clone()]);
                                Some(r.map(|x| new_ref(Obj::Opt(if x.is_null() { None } else { Some(x) }))))
                            }
                            None => ok(a[0].clone()),
                        },
                        "ifPresent" => {
                            if let Some(v) = o {
                                return Some(self.invoke(5, "java/util/function/Consumer", "accept", "(Ljava/lang/Object;)V", vec![a[1].clone(), v.clone()]));
                            }
                            ok(Value::Null)
                        }
                        _ => None,
                    }
                }
            },
            ("java/util/Arrays", "asList") | ("java/util/List", "copyOf") | ("java/util/Set", "copyOf")
            | ("com/google/common/collect/ImmutableList", "copyOf") | ("com/google/common/collect/ImmutableSet", "copyOf")
            | ("java/util/Collections", "unmodifiableList") | ("java/util/Collections", "unmodifiableSet") => ok(list_of(self.list_items(&a[0]))),
            ("java/util/Collections", "emptyList") | ("java/util/Collections", "emptySet") => ok(list_of(vec![])),
            ("java/util/Collections", "singletonList") | ("java/util/Collections", "singleton") => ok(list_of(vec![a[0].clone()])),
            ("com/google/common/collect/Lists", "cartesianProduct") => {
                let lists: Vec<Vec<Value>> = self.list_items(&a[0]).iter().map(|l| self.list_items(l)).collect();
                let mut out: Vec<Vec<Value>> = vec![vec![]];
                for l in &lists {
                    let mut next = vec![];
                    for prefix in &out { for it in l { let mut p = prefix.clone(); p.push(it.clone()); next.push(p); } }
                    out = next;
                }
                if lists.iter().any(|l| l.is_empty()) { out.clear(); }
                ok(list_of(out.into_iter().map(list_of).collect()))
            }
            ("java/util/Arrays", "copyOf") | ("java/util/Arrays", "copyOfRange") => {
                let Some(Obj::Arr { elem, data }) = a[0].obj().map(|o| &**o) else { return ok(Value::Null) };
                let src = data.borrow();
                let (from, to) = if name == "copyOf" { (0usize, a[1].int().max(0) as usize) } else { (a[1].int().max(0) as usize, a[2].int().max(0) as usize) };
                let dv = match elem.as_bytes()[0] { b'J' => Value::Long(0), b'F' => Value::Float(0.0), b'D' => Value::Double(0.0), b'L' | b'[' => Value::Null, _ => Value::Int(0) };
                let out: Vec<Value> = (from..to).map(|i| src.get(i).cloned().unwrap_or_else(|| dv.clone())).collect();
                ok(new_ref(Obj::Arr { elem: elem.clone(), data: RefCell::new(out) }))
            }
            ("java/util/Arrays", "sort") => {
                if let Some(Obj::Arr { data, .. }) = a[0].obj().map(|o| &**o) {
                    let (from, to) = if a.len() >= 3 && pk.get(1) == Some(&'I') { (a[1].int() as usize, a[2].int() as usize) } else { (0, data.borrow().len()) };
                    let mut d = data.borrow_mut();
                    let seg = &mut d[from..to];
                    seg.sort_by(|x, y| match (x.string(), y.string()) { (Some(p), Some(q)) => p.cmp(q), _ => x.double().partial_cmp(&y.double()).unwrap_or(std::cmp::Ordering::Equal) });
                }
                ok(Value::Null)
            }
            ("java/util/Arrays", "equals") => {
                let (x, y) = (self.list_items(&a[0]), self.list_items(&a[1]));
                let mut same = x.len() == y.len();
                if same { for (p, q) in x.iter().zip(y.iter()) { if !self.jeq(p, q) { same = false; break; } } }
                ok(bool_v(same))
            }
            ("java/util/Arrays", "hashCode") => {
                let mut h = 1i32;
                for v in self.list_items(&a[0]) { h = h.wrapping_mul(31).wrapping_add(self.jhash(&v)); }
                ok(Value::Int(h))
            }
            ("java/util/Arrays", "fill") => {
                if let Some(Obj::Arr { data, .. }) = a[0].obj().map(|o| &**o) {
                    let v = a.last().unwrap().clone();
                    for x in data.borrow_mut().iter_mut() {
                        *x = v.clone();
                    }
                }
                ok(Value::Null)
            }
            ("java/util/Map", "entry") | ("java/util/AbstractMap$SimpleEntry", "<init>") => {
                let (k, v) = (a[a.len() - 2].clone(), a[a.len() - 1].clone());
                if name == "<init>" {
                    if let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) {
                        fields.borrow_mut().insert("k".into(), k);
                        fields.borrow_mut().insert("v".into(), v);
                    }
                    return ok(Value::Null);
                }
                let mut f = HashMap::new();
                f.insert("k".to_string(), k);
                f.insert("v".to_string(), v);
                ok(new_ref(Obj::Inst { class: "java/util/Map$Entry".into(), fields: RefCell::new(f) }))
            }
            ("java/util/AbstractMap$SimpleImmutableEntry", "<init>") | ("java/util/AbstractMap$SimpleImmutableEntry", "getKey")
            | ("java/util/AbstractMap$SimpleImmutableEntry", "getValue") | ("java/util/AbstractMap$SimpleEntry", "getKey")
            | ("java/util/AbstractMap$SimpleEntry", "getValue") | ("java/util/Map$Entry", "getKey") | ("java/util/Map$Entry", "getValue") => {
                if name == "<init>" {
                    if let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) {
                        fields.borrow_mut().insert("k".into(), a[1].clone());
                        fields.borrow_mut().insert("v".into(), a[2].clone());
                    }
                    return ok(Value::Null);
                }
                if let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) {
                    return ok(fields.borrow().get(if name == "getKey" { "k" } else { "v" }).cloned().unwrap_or(Value::Null));
                }
                None
            }
            ("$Iter", "hasNext") | ("java/util/Iterator", "hasNext") | ("$Iter", "next") | ("java/util/Iterator", "next") => {
                let Some(Obj::Inst { fields, .. }) = a[0].obj().map(|o| &**o) else { return None };
                let list = fields.borrow().get("list").cloned().unwrap_or(Value::Null);
                let pos = fields.borrow().get("pos").map(|v| v.int()).unwrap_or(0) as usize;
                let items = self.list_items(&list);
                if name == "hasNext" {
                    return ok(bool_v(pos < items.len()));
                }
                match items.get(pos) {
                    Some(v) => { fields.borrow_mut().insert("pos".into(), Value::Int(pos as i32 + 1)); ok(v.clone()) }
                    None => Some(Err(self.exc("java/util/NoSuchElementException", "next"))),
                }
            }
            _ if is_list => self.list_native(class, name, desc, a, &pk),
            _ if is_map => self.map_native(class, name, desc, a, &pk),
            _ => None,
        }
    }

    pub fn callf(&mut self, f: &Value, args: Vec<Value>) -> Res {
        if matches!(f.obj().map(|o| &**o), Some(Obj::Lambda(_))) {
            return self.call_lambda(f, args);
        }
        // A plain object implementing a functional interface (e.g. Guava's Predicates.alwaysTrue()).
        let cls = self.class_of(f);
        for sam in ["test", "apply", "accept", "get", "compare", "applyAsInt", "applyAsLong", "run"] {
            let mut cur = Some(cls.clone());
            while let Some(c) = cur {
                let Some(k) = self.load(&c) else { break };
                if let Some(m) = k.methods.iter().find(|m| m.name == sam && m.code.is_some() && m.access & 0x40 == 0 && parse_desc(&m.desc).0.len() == args.len()) {
                    let d = m.desc.clone();
                    let mut all = vec![f.clone()];
                    all.extend(args);
                    return self.invoke(5, &c, sam, &d, all);
                }
                cur = k.super_name.clone();
            }
        }
        Err(self.exc("java/lang/IllegalStateException", &format!("not a function: {cls}")))
    }

    pub fn compare(&mut self, cmp: &Option<Value>, x: &Value, y: &Value) -> Result<i32, Value> {
        let ord = |v: &Value| -> Option<i32> {
            match v.obj().map(|o| &**o) {
                Some(Obj::Inst { fields, .. }) => fields.borrow().get("$ordinal").map(|o| o.int()),
                _ => None,
            }
        };
        let nat = |a: &Value, b: &Value| -> i32 {
            if let (Some(p), Some(q)) = (ord(a), ord(b)) {
                return (p > q) as i32 - (p < q) as i32;
            }
            match (a.string(), b.string()) {
                (Some(p), Some(q)) => p.cmp(q) as i32,
                _ => a.double().partial_cmp(&b.double()).map(|o| o as i32).unwrap_or(0),
            }
        };
        match cmp {
            Some(f) if !f.is_null() => Ok(self.callf(f, vec![x.clone(), y.clone()])?.int()),
            _ => Ok(nat(x, y)),
        }
    }

    fn list_native(&mut self, _class: &str, name: &str, desc: &str, a: &[Value], pk: &[char]) -> Option<Res> {
        match name {
            "<init>" => {
                if let (Some(Obj::List(l)), Some(src)) = (a[0].obj().map(|o| &**o), a.get(1)) {
                    if !matches!(src, Value::Int(_)) {
                        let items = self.list_items(src);
                        l.borrow_mut().extend(items);
                    }
                }
                return ok(Value::Null);
            }
            "of" | "newArrayList" | "newHashSet" | "newLinkedHashSet" | "newArrayListWithCapacity" | "builder" | "newLinkedList" | "newTreeSet" => {
                let mut items = vec![];
                for (i, v) in a.iter().enumerate() {
                    if pk.get(i) == Some(&'L') && desc.contains("[Ljava/lang/Object;") && matches!(v.obj().map(|o| &**o), Some(Obj::Arr { .. })) {
                        items.extend(self.list_items(v));
                    } else if name == "of" {
                        items.push(v.clone());
                    }
                }
                return ok(list_of(items));
            }
            _ => {}
        }
        let Some(Obj::List(l)) = a.first().and_then(|v| v.obj()).map(|o| &**o) else { return None };
        match name {
            "add" | "addLast" | "addFirst" => {
                if pk.len() == 2 {
                    let i = (a[1].int() as usize).min(l.borrow().len());
                    l.borrow_mut().insert(i, a[2].clone());
                    ok(Value::Null)
                } else {
                    let dup = _class.contains("Set") && { let items = l.borrow().clone(); items.iter().any(|x| self.jeq(x, &a[1])) };
                    if !dup {
                        l.borrow_mut().push(a[1].clone());
                    }
                    ok(if desc.ends_with(")Z") { bool_v(!dup) } else { a[0].clone() })
                }
            }
            "addAll" => {
                let items = self.list_items(a.last().unwrap());
                l.borrow_mut().extend(items);
                ok(if desc.ends_with(")Z") { bool_v(true) } else { a[0].clone() })
            }
            "build" | "toList" | "copyOf" => ok(list_of(l.borrow().clone())),
            "get" | "getFirst" => {
                let i = if name == "getFirst" { 0 } else { a[1].int() as usize };
                l.borrow().get(i).cloned().map(Ok).or_else(|| Some(Err(self.exc("java/lang/IndexOutOfBoundsException", "get"))))
            }
            "set" => { let i = a[1].int() as usize; let old = l.borrow()[i].clone(); l.borrow_mut()[i] = a[2].clone(); ok(old) }
            "size" => ok(Value::Int(l.borrow().len() as i32)),
            "isEmpty" => ok(bool_v(l.borrow().is_empty())),
            "clear" => { l.borrow_mut().clear(); ok(Value::Null) }
            "contains" => { let items = l.borrow().clone(); let r = items.iter().any(|x| self.jeq(x, &a[1])); ok(bool_v(r)) }
            "indexOf" => { let items = l.borrow().clone(); let r = items.iter().position(|x| self.jeq(x, &a[1])).map(|i| i as i32).unwrap_or(-1); ok(Value::Int(r)) }
            "toArray" => ok(new_ref(Obj::Arr { elem: "Ljava/lang/Object;".into(), data: RefCell::new(l.borrow().clone()) })),
            "forEach" => {
                let items = l.borrow().clone();
                for it in items {
                    if let Err(e) = self.invoke(5, "java/util/function/Consumer", "accept", "(Ljava/lang/Object;)V", vec![a[1].clone(), it]) {
                        return Some(Err(e));
                    }
                }
                ok(Value::Null)
            }
            "stream" | "parallelStream" | "boxed" | "asLongStream" | "asDoubleStream" | "sequential" | "parallel" | "unordered" | "onClose" | "reversed" | "copyOf2" => {
                let mut v = l.borrow().clone();
                if name == "reversed" { v.reverse(); }
                ok(list_of(v))
            }
            "filter" | "map" | "mapToInt" | "mapToObj" | "mapToLong" | "mapToDouble" | "peek" | "forEachOrdered" | "anyMatch" | "allMatch" | "noneMatch" | "flatMap" | "takeWhile" | "dropWhile" => {
                let items = l.borrow().clone();
                let f = a[1].clone();
                let mut out = vec![];
                for it in items {
                    let r = match self.callf(&f, vec![it.clone()]) { Ok(r) => r, Err(e) => return Some(Err(e)) };
                    match name {
                        "filter" => if r.int() != 0 { out.push(it) },
                        "peek" | "forEachOrdered" => out.push(it),
                        "anyMatch" => if r.int() != 0 { return ok(bool_v(true)) },
                        "noneMatch" => if r.int() != 0 { return ok(bool_v(false)) },
                        "allMatch" => if r.int() == 0 { return ok(bool_v(false)) },
                        "flatMap" => out.extend(self.list_items(&r)),
                        "takeWhile" => { if r.int() != 0 { out.push(it) } else { break } }
                        _ => out.push(r),
                    }
                }
                match name { "anyMatch" => ok(bool_v(false)), "allMatch" | "noneMatch" => ok(bool_v(true)), "forEachOrdered" => ok(Value::Null), _ => ok(list_of(out)) }
            }
            "sorted" | "sort" => {
                let mut items = l.borrow().clone();
                let cmp = a.get(1).cloned();
                // insertion sort (stable) with a Java comparator
                for i in 1..items.len() {
                    let mut j = i;
                    while j > 0 {
                        let c = match self.compare(&cmp, &items[j - 1], &items[j]) { Ok(c) => c, Err(e) => return Some(Err(e)) };
                        if c > 0 { items.swap(j - 1, j); j -= 1; } else { break; }
                    }
                }
                if name == "sort" { *l.borrow_mut() = items; return ok(Value::Null); }
                ok(list_of(items))
            }
            "distinct" => {
                let items = l.borrow().clone();
                let mut out: Vec<Value> = vec![];
                for it in items { if !out.iter().any(|x| self.jeq(x, &it)) { out.push(it); } }
                ok(list_of(out))
            }
            "limit" => ok(list_of(l.borrow().iter().take(a[1].long() as usize).cloned().collect())),
            "skip" => ok(list_of(l.borrow().iter().skip(a[1].long() as usize).cloned().collect())),
            "count" => ok(Value::Long(l.borrow().len() as i64)),
            "sum" => ok(Value::Int(l.borrow().iter().map(|v| v.int()).sum())),
            "findFirst" | "findAny" => ok(new_ref(Obj::Opt(l.borrow().first().cloned()))),
            "collect" if a.len() == 4 => {
                let cont = match self.callf(&a[1], vec![]) { Ok(v) => v, Err(e) => return Some(Err(e)) };
                let items = l.borrow().clone();
                for it in items {
                    if let Err(e) = self.callf(&a[2], vec![cont.clone(), it]) { return Some(Err(e)); }
                }
                ok(cont)
            }
            "collect" => {
                let Some(Obj::Inst { fields, .. }) = a[1].obj().map(|o| &**o) else { return ok(list_of(l.borrow().clone())) };
                let kind = fields.borrow().get("kind").and_then(|v| v.string().map(String::from)).unwrap_or_default();
                let items = l.borrow().clone();
                match kind.as_str() {
                    "joining" => {
                        let d = fields.borrow().get("a0").and_then(|v| v.string().map(String::from)).unwrap_or_default();
                        let parts: Vec<String> = items.iter().map(|v| self.show(v, 'L')).collect();
                        ok(jstr(parts.join(&d)))
                    }
                    "of" => {
                        let g = |k: &str| fields.borrow().get(k).cloned();
                        let (sup, acc) = (g("a0").unwrap(), g("a1").unwrap());
                        let fin = g("a3").filter(|f| matches!(f.obj().map(|o| &**o), Some(Obj::Lambda(_)) | Some(Obj::Inst { .. })));
                        let cont = match self.callf(&sup, vec![]) { Ok(v) => v, Err(e) => return Some(Err(e)) };
                        for it in items {
                            if let Err(e) = self.callf(&acc, vec![cont.clone(), it]) { return Some(Err(e)); }
                        }
                        match fin { Some(f) => Some(self.callf(&f, vec![cont])), None => ok(cont) }
                    }
                    "toMap" | "toUnmodifiableMap" => {
                        let (kf, vf) = (fields.borrow().get("a0").cloned().unwrap(), fields.borrow().get("a1").cloned().unwrap());
                        let mut m = vec![];
                        for it in items {
                            let k = match self.callf(&kf, vec![it.clone()]) { Ok(r) => r, Err(e) => return Some(Err(e)) };
                            let v = match self.callf(&vf, vec![it]) { Ok(r) => r, Err(e) => return Some(Err(e)) };
                            m.push((k, v));
                        }
                        ok(new_ref(Obj::Map(RefCell::new(JMap::from(m)))))
                    }
                    _ => ok(list_of(items)),
                }
            }
            "toArray" if a.len() == 2 => {
                let items = l.borrow().clone();
                let arr = match self.callf(&a[1], vec![Value::Int(items.len() as i32)]) { Ok(r) => r, Err(e) => return Some(Err(e)) };
                if let Some(Obj::Arr { data, .. }) = arr.obj().map(|o| &**o) { *data.borrow_mut() = items; }
                ok(arr)
            }
            "iterator" | "listIterator" | "spliterator" => {
                let mut f = HashMap::new();
                f.insert("list".to_string(), list_of(l.borrow().clone()));
                f.insert("pos".to_string(), Value::Int(0));
                ok(new_ref(Obj::Inst { class: "$Iter".into(), fields: RefCell::new(f) }))
            }
            _ => None,
        }
    }

    fn map_native(&mut self, class: &str, name: &str, _desc: &str, a: &[Value], pk: &[char]) -> Option<Res> {
        match name {
            "<init>" => return ok(Value::Null),
            "of" | "newHashMap" | "newLinkedHashMap" | "newTreeMap" | "newEnumMap" | "newIdentityHashMap" | "builder" | "ofEntries" | "copyOf" => {
                let mut m: Vec<(Value, Value)> = vec![];
                if name == "of" {
                    for p in a.chunks(2) {
                        m.push((p[0].clone(), p.get(1).cloned().unwrap_or(Value::Null)));
                    }
                } else if name == "copyOf" {
                    if let Some(Obj::Map(src)) = a[0].obj().map(|o| &**o) {
                        m = src.borrow().e.clone();
                    }
                }
                if class.contains("Sorted") {
                    m.sort_by(|x, y| match (x.0.string(), y.0.string()) { (Some(p), Some(q)) => p.cmp(q), _ => x.0.double().partial_cmp(&y.0.double()).unwrap_or(std::cmp::Ordering::Equal) });
                }
                return ok(new_ref(Obj::Map(RefCell::new(JMap::from(m)))));
            }
            _ => {}
        }
        let Some(Obj::Map(m)) = a.first().and_then(|v| v.obj()).map(|o| &**o) else { return None };
        let find = |vm: &mut Vm, k: &Value| -> Option<usize> { vm.map_find(m, k) };
        match name {
            "put" | "putIfAbsent" => {
                let i = find(self, &a[1]);
                let old = i.map(|i| m.borrow().e[i].1.clone()).unwrap_or(Value::Null);
                match i {
                    Some(i) => { if name == "put" { m.borrow_mut().e[i].1 = a[2].clone(); } }
                    None => m.borrow_mut().e.push((a[1].clone(), a[2].clone())),
                }
                ok(if class.contains("Builder") { a[0].clone() } else { old })
            }
            "putAll" => {
                if let Some(Obj::Map(src)) = a[1].obj().map(|o| &**o) {
                    for (k, v) in src.borrow().e.clone() {
                        match find(self, &k) { Some(i) => m.borrow_mut().e[i].1 = v, None => m.borrow_mut().e.push((k, v)) }
                    }
                }
                ok(a[0].clone())
            }
            "intern" => {
                if let Some(i) = find(self, &a[1]) { return ok(m.borrow().e[i].0.clone()); }
                m.borrow_mut().e.push((a[1].clone(), a[1].clone()));
                ok(a[1].clone())
            }
            "get" | "getOrDefault" => {
                let i = find(self, &a[1]);
                ok(match i { Some(i) => m.borrow().e[i].1.clone(), None => a.get(2).cloned().unwrap_or(Value::Null) })
            }
            "containsKey" => { let i = find(self, &a[1]); ok(bool_v(i.is_some())) }
            "size" => ok(Value::Int(m.borrow().e.len() as i32)),
            "isEmpty" => ok(bool_v(m.borrow().e.is_empty())),
            "remove" => { let i = find(self, &a[1]); ok(match i { Some(i) => { let mut b = m.borrow_mut(); let r = b.e.remove(i).1; b.idx.clear(); b.indexed = 0; r } None => Value::Null }) }
            "clear" => { *m.borrow_mut() = JMap::default(); ok(Value::Null) }
            "build" | "buildOrThrow" | "buildKeepingLast" => {
                let mut cl = m.borrow().clone();
                if class.contains("Sorted") {
                    cl.e.sort_by(|x, y| match (x.0.string(), y.0.string()) { (Some(p), Some(q)) => p.cmp(q), _ => x.0.double().partial_cmp(&y.0.double()).unwrap_or(std::cmp::Ordering::Equal) });
                    cl.idx.clear(); cl.indexed = 0;
                }
                ok(new_ref(Obj::Map(RefCell::new(cl))))
            }
            "keySet" | "values" => ok(list_of(m.borrow().e.iter().map(|(k, v)| if name == "keySet" { k.clone() } else { v.clone() }).collect())),
            "computeIfAbsent" => {
                if let Some(i) = find(self, &a[1]) {
                    return ok(m.borrow().e[i].1.clone());
                }
                let r = self.invoke(5, "java/util/function/Function", "apply", "(Ljava/lang/Object;)Ljava/lang/Object;", vec![a[2].clone(), a[1].clone()]);
                match r { Ok(v) => { m.borrow_mut().e.push((a[1].clone(), v.clone())); ok(v) } Err(e) => Some(Err(e)) }
            }
            "forEach" => {
                let entries = m.borrow().e.clone();
                for (k, v) in entries {
                    if let Err(e) = self.callf(&a[1], vec![k, v]) { return Some(Err(e)); }
                }
                ok(Value::Null)
            }
            "entrySet" => {
                let items: Vec<Value> = m.borrow().e.iter().map(|(k, v)| {
                    let mut f = HashMap::new();
                    f.insert("k".to_string(), k.clone());
                    f.insert("v".to_string(), v.clone());
                    new_ref(Obj::Inst { class: "java/util/Map$Entry".into(), fields: RefCell::new(f) })
                }).collect();
                ok(list_of(items))
            }
            _ => { let _ = pk; None }
        }
    }
}
