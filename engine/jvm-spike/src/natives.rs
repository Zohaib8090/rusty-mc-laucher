//! Hand-written Rust versions of the few Java standard-library (and library) calls the
//! startup code makes. Everything not listed here is counted as "unresolved".

use crate::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const LISTS: [&str; 14] = [
    "java/util/List", "java/util/ArrayList", "java/util/LinkedList", "java/util/Collection",
    "java/util/Set", "java/util/HashSet", "java/util/LinkedHashSet", "java/util/TreeSet",
    "com/google/common/collect/ImmutableList", "com/google/common/collect/ImmutableSet",
    "com/google/common/collect/Lists", "com/google/common/collect/Sets",
    "com/google/common/collect/ImmutableList$Builder", "com/google/common/collect/ImmutableSet$Builder",
];
const MAPS: [&str; 12] = [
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
        if LISTS.contains(&class) && !class.contains("common") {
            return list_of(vec![]);
        }
        if MAPS.contains(&class) && !class.contains("common") {
            return new_ref(Obj::Map(RefCell::new(vec![])));
        }
        match class {
            "java/lang/StringBuilder" | "java/lang/StringBuffer" => new_ref(Obj::Sb(RefCell::new(String::new()))),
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

    fn list_items(&self, v: &Value) -> Vec<Value> {
        match v.obj().map(|o| &**o) {
            Some(Obj::List(l)) => l.borrow().clone(),
            Some(Obj::Arr { data, .. }) => data.borrow().clone(),
            Some(Obj::Map(m)) => m.borrow().iter().map(|(k, _)| k.clone()).collect(),
            _ => vec![],
        }
    }

    pub fn native(&mut self, class: &str, name: &str, desc: &str, a: &[Value]) -> Option<Res> {
        let (pk, _) = parse_desc(desc);
        let is_list = LISTS.contains(&class);
        let is_map = MAPS.contains(&class);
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
            ("java/lang/Object", "hashCode") => ok(Value::Int(self.jhash(&a[0]))),
            ("java/lang/Object", "equals") => ok(bool_v(self.jeq(&a[0], &a[1]))),
            ("java/lang/Object", "toString") => {
                let s = self.show(&a[0], 'L');
                ok(jstr(s))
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
            ("java/lang/Class", "desiredAssertionStatus") => ok(bool_v(false)),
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
                    "format" | "formatted" => ok(jstr(s)),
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
            ("java/util/Map$Entry", "getKey") | ("java/util/Map$Entry", "getValue") => {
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
            "iterator" | "listIterator" | "stream" | "spliterator" => {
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
                        m = src.borrow().clone();
                    }
                }
                return ok(new_ref(Obj::Map(RefCell::new(m))));
            }
            _ => {}
        }
        let Some(Obj::Map(m)) = a.first().and_then(|v| v.obj()).map(|o| &**o) else { return None };
        let find = |vm: &mut Vm, k: &Value| -> Option<usize> {
            let keys: Vec<Value> = m.borrow().iter().map(|(k, _)| k.clone()).collect();
            keys.iter().position(|x| vm.jeq(x, k))
        };
        match name {
            "put" | "putIfAbsent" => {
                let i = find(self, &a[1]);
                let old = i.map(|i| m.borrow()[i].1.clone()).unwrap_or(Value::Null);
                match i {
                    Some(i) => { if name == "put" { m.borrow_mut()[i].1 = a[2].clone(); } }
                    None => m.borrow_mut().push((a[1].clone(), a[2].clone())),
                }
                ok(if class.contains("Builder") { a[0].clone() } else { old })
            }
            "putAll" => {
                if let Some(Obj::Map(src)) = a[1].obj().map(|o| &**o) {
                    for (k, v) in src.borrow().clone() {
                        match find(self, &k) { Some(i) => m.borrow_mut()[i].1 = v, None => m.borrow_mut().push((k, v)) }
                    }
                }
                ok(a[0].clone())
            }
            "get" | "getOrDefault" => {
                let i = find(self, &a[1]);
                ok(match i { Some(i) => m.borrow()[i].1.clone(), None => a.get(2).cloned().unwrap_or(Value::Null) })
            }
            "containsKey" => { let i = find(self, &a[1]); ok(bool_v(i.is_some())) }
            "size" => ok(Value::Int(m.borrow().len() as i32)),
            "isEmpty" => ok(bool_v(m.borrow().is_empty())),
            "remove" => { let i = find(self, &a[1]); ok(match i { Some(i) => m.borrow_mut().remove(i).1, None => Value::Null }) }
            "clear" => { m.borrow_mut().clear(); ok(Value::Null) }
            "build" | "buildOrThrow" | "buildKeepingLast" => ok(new_ref(Obj::Map(RefCell::new(m.borrow().clone())))),
            "keySet" | "values" => ok(list_of(m.borrow().iter().map(|(k, v)| if name == "keySet" { k.clone() } else { v.clone() }).collect())),
            "computeIfAbsent" => {
                if let Some(i) = find(self, &a[1]) {
                    return ok(m.borrow()[i].1.clone());
                }
                let r = self.invoke(5, "java/util/function/Function", "apply", "(Ljava/lang/Object;)Ljava/lang/Object;", vec![a[2].clone(), a[1].clone()]);
                match r { Ok(v) => { m.borrow_mut().push((a[1].clone(), v.clone())); ok(v) } Err(e) => Some(Err(e)) }
            }
            "entrySet" => {
                let items: Vec<Value> = m.borrow().iter().map(|(k, v)| {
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
