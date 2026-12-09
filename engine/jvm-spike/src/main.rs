//! Phase 0b spike: a tiny bytecode interpreter that runs Minecraft's own table-building code
//! (static initialisers) from the player's `client.jar`, with no Java. Anything it cannot do is
//! counted and printed, so the size of the missing library surface is visible.

mod classfile;
mod natives;

use classfile::{Class, Cp};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::rc::Rc;

pub type Res = Result<Value, Value>;

#[derive(Clone)]
pub enum Value {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Null,
    Ref(Rc<Obj>),
}

pub enum Obj {
    Inst { class: String, fields: RefCell<HashMap<String, Value>> },
    Arr { elem: String, data: RefCell<Vec<Value>> },
    Str(String),
    Boxed(String, Value),
    Class(String),
    Lambda(Lambda),
    List(RefCell<Vec<Value>>),
    Map(RefCell<JMap>),
    Sb(RefCell<String>),
    Opt(Option<Value>),
    Rd(RefCell<(Vec<char>, usize)>),
    In(RefCell<(Vec<u8>, usize)>),
}

/// Insertion-ordered map with a hash index (built lazily) so lookups stay fast.
#[derive(Default, Clone)]
pub struct JMap {
    pub e: Vec<(Value, Value)>,
    pub idx: HashMap<i32, Vec<usize>>,
    pub indexed: usize,
}

impl From<Vec<(Value, Value)>> for JMap {
    fn from(e: Vec<(Value, Value)>) -> JMap {
        JMap { e, idx: HashMap::new(), indexed: 0 }
    }
}

pub struct Lambda {
    pub iface: String,
    pub sam: String,
    pub sam_ret: char,
    pub kind: u8,
    pub class: String,
    pub name: String,
    pub desc: String,
    pub captured: Vec<Value>,
}

impl Value {
    pub fn int(&self) -> i32 {
        match self {
            Value::Int(i) => *i,
            Value::Ref(o) => match &**o {
                Obj::Boxed(_, v) => v.int(),
                _ => 0,
            },
            _ => 0,
        }
    }
    pub fn long(&self) -> i64 {
        match self {
            Value::Long(i) => *i,
            Value::Int(i) => *i as i64,
            Value::Ref(o) => match &**o {
                Obj::Boxed(_, v) => v.long(),
                _ => 0,
            },
            _ => 0,
        }
    }
    pub fn float(&self) -> f32 {
        match self {
            Value::Float(f) => *f,
            Value::Double(d) => *d as f32,
            Value::Int(i) => *i as f32,
            Value::Ref(o) => match &**o {
                Obj::Boxed(_, v) => v.float(),
                _ => 0.0,
            },
            _ => 0.0,
        }
    }
    pub fn double(&self) -> f64 {
        match self {
            Value::Double(d) => *d,
            Value::Float(f) => *f as f64,
            Value::Int(i) => *i as f64,
            Value::Long(i) => *i as f64,
            Value::Ref(o) => match &**o {
                Obj::Boxed(_, v) => v.double(),
                _ => 0.0,
            },
            _ => 0.0,
        }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
    pub fn wide(&self) -> bool {
        matches!(self, Value::Long(_) | Value::Double(_))
    }
    pub fn obj(&self) -> Option<&Rc<Obj>> {
        match self {
            Value::Ref(o) => Some(o),
            _ => None,
        }
    }
    pub fn string(&self) -> Option<&str> {
        match self {
            Value::Ref(o) => match &**o {
                Obj::Str(s) => Some(s),
                _ => None,
            },
            _ => None,
        }
    }
}

pub fn new_ref(o: Obj) -> Value {
    Value::Ref(Rc::new(o))
}
pub fn jstr(s: impl Into<String>) -> Value {
    new_ref(Obj::Str(s.into()))
}
/// A placeholder object for a library class we do not have (so the run can continue).
pub fn ghost_for(d: &str) -> Value {
    if d.starts_with('L') && d.ends_with(';') {
        let n = &d[1..d.len() - 1];
        if n == "java/lang/String" {
            return jstr("");
        }
        return new_ref(Obj::Inst { class: n.to_string(), fields: RefCell::new(HashMap::new()) });
    }
    Value::Null
}

pub fn default_for(d: &str) -> Value {
    match d.as_bytes()[0] {
        b'Z' | b'B' | b'C' | b'S' | b'I' => Value::Int(0),
        b'J' => Value::Long(0),
        b'F' => Value::Float(0.0),
        b'D' => Value::Double(0.0),
        _ => Value::Null,
    }
}

/// Splits a method descriptor into argument kinds and the return kind.
pub fn parse_desc(d: &str) -> (Vec<char>, char) {
    let b = d.as_bytes();
    let mut i = 1;
    let mut args = vec![];
    while b[i] != b')' {
        let start = i;
        while b[i] == b'[' {
            i += 1;
        }
        if b[i] == b'L' {
            while b[i] != b';' {
                i += 1;
            }
        }
        i += 1;
        args.push(if b[start] == b'[' || b[start] == b'L' { 'L' } else { b[start] as char });
    }
    (args, b[i + 1] as char)
}

pub struct Vm {
    jars: Vec<zip::ZipArchive<File>>,
    classes: HashMap<String, Option<Rc<Class>>>,
    pub statics: HashMap<(String, String), Value>,
    init: HashMap<String, bool>,
    pub unresolved: HashMap<String, usize>,
    pub registered: Vec<String>,
    pub steps: u64,
    depth: usize,
    stack: Vec<String>,
    pub err_stack: Option<Vec<String>>,
    pub err_stacks: HashMap<usize, Vec<String>>,
    pub prof: HashMap<String, u64>,
    trace: Option<String>,
}

fn arith_exc(vm: &mut Vm) -> Value {
    vm.exc("java/lang/ArithmeticException", "/ by zero")
}

impl Vm {
    pub fn new(path: &str) -> Vm {
        let mut jars = vec![zip::ZipArchive::new(File::open(path).expect("open jar")).expect("zip")];
        // The libraries folder next to the client jar holds the official library jars.
        if let Some(dir) = std::path::Path::new(path).parent().map(|p| p.join("libraries")) {
            if let Ok(rd) = std::fs::read_dir(dir) {
                let mut names: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "jar").unwrap_or(false)).collect();
                names.sort();
                for p in names {
                    jars.push(zip::ZipArchive::new(File::open(p).expect("open lib")).expect("zip"));
                }
            }
        }
        Vm {
            jars,
            classes: HashMap::new(),
            statics: HashMap::new(),
            init: HashMap::new(),
            unresolved: HashMap::new(),
            registered: vec![],
            steps: 0,
            depth: 0,
            stack: vec![],
            err_stack: None,
            err_stacks: HashMap::new(),
            prof: HashMap::new(),
            trace: std::env::var("TRACE").ok(),
        }
    }

    pub fn load(&mut self, name: &str) -> Option<Rc<Class>> {
        if let Some(c) = self.classes.get(name) {
            return c.clone();
        }
        let entry = format!("{name}.class");
        let found = self.read_entry(&entry).map(|buf| Rc::new(classfile::parse(&buf)));
        self.classes.insert(name.to_string(), found.clone());
        found
    }

    pub fn read_entry(&mut self, entry: &str) -> Option<Vec<u8>> {
        for j in self.jars.iter_mut() {
            if let Ok(mut f) = j.by_name(entry) {
                let mut buf = Vec::new();
                std::io::Read::read_to_end(&mut f, &mut buf).unwrap();
                return Some(buf);
            }
        }
        None
    }

    pub fn exc(&mut self, class: &str, msg: &str) -> Value {
        let mut f = HashMap::new();
        f.insert("message".to_string(), jstr(msg));
        new_ref(Obj::Inst { class: class.to_string(), fields: RefCell::new(f) })
    }

    pub fn note(&mut self, what: String) {
        *self.unresolved.entry(what).or_insert(0) += 1;
    }

    pub fn assignable(&mut self, sub: &str, sup: &str) -> bool {
        if sub == sup || sup == "java/lang/Object" {
            return true;
        }
        if let Some(c) = self.load(sub) {
            if let Some(s) = c.super_name.clone() {
                if self.assignable(&s, sup) {
                    return true;
                }
            }
            for i in c.interfaces.clone() {
                if self.assignable(&i, sup) {
                    return true;
                }
            }
            return false;
        }
        // Unknown (outside the jar): guess from the name.
        let sup_of = if sub == "java/lang/RuntimeException" {
            "java/lang/Exception"
        } else if sub.ends_with("Exception") && sub != "java/lang/Exception" {
            if matches!(sub, "java/io/IOException" | "java/lang/InterruptedException") {
                "java/lang/Exception"
            } else {
                "java/lang/RuntimeException"
            }
        } else if sub == "java/lang/Exception" || sub.ends_with("Error") {
            "java/lang/Throwable"
        } else {
            return false;
        };
        self.assignable(sup_of, sup)
    }

    pub fn class_of(&self, v: &Value) -> String {
        match v {
            Value::Ref(o) => match &**o {
                Obj::Inst { class, .. } => class.clone(),
                Obj::Str(_) => "java/lang/String".into(),
                Obj::Boxed(c, _) => c.clone(),
                Obj::Class(_) => "java/lang/Class".into(),
                Obj::Lambda(l) => l.iface.clone(),
                Obj::List(_) => "java/util/ArrayList".into(),
                Obj::Map(_) => "java/util/HashMap".into(),
                Obj::Sb(_) => "java/lang/StringBuilder".into(),
                Obj::Opt(_) => "java/util/Optional".into(),
                Obj::Rd(_) => "java/io/Reader".into(),
                Obj::In(_) => "java/io/InputStream".into(),
                Obj::Arr { elem, .. } => format!("[{elem}"),
            },
            _ => "java/lang/Object".into(),
        }
    }

    pub fn instance_of(&mut self, v: &Value, target: &str) -> bool {
        if v.is_null() {
            return false;
        }
        if target == "java/lang/Object" {
            return true;
        }
        let c = self.class_of(v);
        if c.starts_with('[') {
            return target.starts_with('[');
        }
        if let Some(Obj::Lambda(l)) = v.obj().map(|o| &**o) {
            let i = l.iface.clone();
            return self.assignable(&i, target);
        }
        const COLL: [&str; 6] = [
            "java/util/List", "java/util/Collection", "java/lang/Iterable",
            "java/util/ArrayList", "java/util/Set", "java/util/SequencedCollection",
        ];
        match v.obj().map(|o| &**o) {
            Some(Obj::List(_)) => return COLL.contains(&target),
            Some(Obj::Map(_)) => return target == "java/util/Map" || target == "java/util/HashMap",
            Some(Obj::Str(_)) => {
                return matches!(target, "java/lang/String" | "java/lang/CharSequence" | "java/lang/Comparable")
            }
            Some(Obj::Boxed(..)) => {
                return target == c || matches!(target, "java/lang/Number" | "java/lang/Comparable")
            }
            _ => {}
        }
        self.assignable(&c, target)
    }

    fn find_in_chain(&mut self, class: &str, name: &str, desc: &str) -> Option<(Rc<Class>, usize)> {
        let c = self.load(class)?;
        if let Some(&i) = c.method_index.get(&(name.to_string(), desc.to_string())) {
            if c.methods[i].code.is_some() {
                return Some((c, i));
            }
        }
        if let Some(s) = c.super_name.clone() {
            if let Some(r) = self.find_in_chain(&s, name, desc) {
                return Some(r);
            }
        }
        for i in c.interfaces.clone() {
            if let Some(r) = self.find_in_chain(&i, name, desc) {
                return Some(r);
            }
        }
        None
    }

    pub fn ensure_init(&mut self, class: &str) -> Result<(), Value> {
        if self.init.contains_key(class) {
            return Ok(());
        }
        self.init.insert(class.to_string(), true);
        let Some(c) = self.load(class) else { return Ok(()) };
        if let Some(s) = c.super_name.clone() {
            self.ensure_init(&s)?;
        }
        for f in &c.fields {
            if f.access & 8 != 0 {
                let v = match f.constant.map(|i| &c.cp[i as usize]) {
                    Some(Cp::Int(i)) => Value::Int(*i),
                    Some(Cp::Long(i)) => Value::Long(*i),
                    Some(Cp::Float(i)) => Value::Float(*i),
                    Some(Cp::Double(i)) => Value::Double(*i),
                    Some(Cp::Str(i)) => jstr(c.utf8(*i)),
                    _ => default_for(&f.desc),
                };
                self.statics.insert((class.to_string(), f.name.clone()), v);
            }
        }
        if c.find_method("<clinit>", "()V").is_some() {
            self.invoke_static(class, "<clinit>", "()V", vec![])?;
        }
        Ok(())
    }

    fn static_owner(&mut self, class: &str, field: &str) -> String {
        let mut cur = Some(class.to_string());
        while let Some(n) = cur {
            if let Some(c) = self.load(&n) {
                if c.fields.iter().any(|f| f.name == field && f.access & 8 != 0) {
                    return n;
                }
                for i in c.interfaces.clone() {
                    let o = self.static_owner(&i, field);
                    if self.statics.contains_key(&(o.clone(), field.to_string())) {
                        return o;
                    }
                }
                cur = c.super_name.clone();
            } else {
                break;
            }
        }
        class.to_string()
    }

    pub fn invoke_static(&mut self, class: &str, name: &str, desc: &str, args: Vec<Value>) -> Res {
        self.ensure_init(class)?;
        self.invoke(6, class, name, desc, args)
    }

    /// kind: 5 virtual, 6 static, 7 special, 9 interface.
    pub fn invoke(&mut self, kind: u8, class: &str, name: &str, desc: &str, args: Vec<Value>) -> Res {
        if class == "net/minecraft/world/level/block/Blocks" && name == "register" {
            if let Some(s) = args.iter().find_map(|a| a.string()) {
                self.registered.push(s.to_string());
            }
        }
        if let (Some(t), Some(top)) = (&self.trace, self.stack.last()) {
            if top.starts_with(t.as_str()) {
                let shown: Vec<String> = args.iter().map(|v| match v { Value::Ref(o) => match &**o { Obj::Str(s) => format!("\"{s}\""), Obj::Inst { class, .. } => format!("<{class}>"), Obj::Arr { data, .. } => format!("arr[{}]", data.borrow().len()), Obj::List(l) => format!("list[{}]", l.borrow().len()), _ => "<obj>".into() }, Value::Int(i) => i.to_string(), Value::Null => "null".into(), _ => "?".into() }).collect();
                eprintln!("TRACE {top} -> {class}.{name}{desc} ({})", shown.join(", "));
            }
        }
        // JSON text -> Gson tree, done in Rust (Gson's own reader needs deep Java reflection).
        if class == "net/minecraft/util/GsonHelper" && name == "parse" && desc.ends_with("Lcom/google/gson/JsonObject;") {
            let text = match args[0].obj().map(|o| &**o) {
                Some(Obj::Rd(r)) => { let r = r.borrow(); r.0[r.1..].iter().collect::<String>() }
                Some(Obj::Str(s)) => s.clone(),
                _ => String::new(),
            };
            return match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(j) => self.build_json(&j),
                Err(e) => Err(self.exc("com/google/gson/JsonSyntaxException", &e.to_string())),
            };
        }
        // Logging is not needed to build tables: loggers are inert placeholders.
        if class == "org/slf4j/LoggerFactory" || class == "com/mojang/logging/LogUtils" {
            return Ok(ghost_for("Lorg/slf4j/Logger;"));
        }
        if class.starts_with("io/netty/util/internal/logging/") && name != "<init>" {
            let (_, ret) = parse_desc(desc);
            return Ok(match ret { 'L' => ghost_for(&desc[desc.rfind(')').unwrap() + 1..]), 'V' => Value::Null, c => default_for(&c.to_string()) });
        }
        if class.starts_with("org/slf4j/Logger") || class.starts_with("org/apache/logging/log4j/") {
            let (_, ret) = parse_desc(desc);
            return Ok(match ret { 'V' | 'L' => Value::Null, c => default_for(&c.to_string()) });
        }
        let mut start = class.to_string();
        if kind == 5 || kind == 9 {
            let recv = args[0].clone();
            if recv.is_null() {
                self.note(format!("NPE {class}.{name}"));
                return Err(self.exc("java/lang/NullPointerException", name));
            }
            if let Some(Obj::Lambda(l)) = recv.obj().map(|o| &**o) {
                if l.sam == name {
                    return self.call_lambda(&recv, args[1..].to_vec());
                }
            }
            start = self.class_of(&recv);
            if start.starts_with('[') {
                start = "java/lang/Object".into();
            }
        }
        // Some library classes are replaced by simple Rust ones (their own code needs JDK internals).
        if class.starts_with("com/google/common/collect/") && name != "<init>" {
            if let Some(r) = self.native(class, name, desc, &args) {
                return r;
            }
        }
        let want_virtual = kind != 6 && kind != 7;
        if let Some((c, i)) = self.find_in_chain(&start, name, desc) {
            let _ = want_virtual;
            return self.run(c, i, args);
        }
        if start != class {
            if let Some((c, i)) = self.find_in_chain(class, name, desc) {
                return self.run(c, i, args);
            }
        }
        // Hand-written versions: try the object's class chain (it may extend a JDK class), then the named class.
        for first in [start.clone(), class.to_string()] {
            let mut cur = Some(first);
            while let Some(n) = cur {
                if let Some(r) = self.native(&n, name, desc, &args) {
                    return r;
                }
                cur = self.load(&n).and_then(|c| c.super_name.clone());
            }
        }
        if let Some(r) = self.native("java/lang/Object", name, desc, &args) {
            return r;
        }
        if kind == 5 || kind == 9 {
            self.note(format!("{class}.{name}{desc}  [on {start}]"));
        } else {
            self.note(format!("{class}.{name}{desc}"));
        }
        let (_, ret) = parse_desc(desc);
        Ok(match ret {
            'V' => Value::Null,
            'L' => ghost_for(&desc[desc.rfind(')').unwrap() + 1..]),
            c => default_for(&c.to_string()),
        })
    }

    pub fn call_lambda(&mut self, recv: &Value, args: Vec<Value>) -> Res {
        let Some(Obj::Lambda(l)) = recv.obj().map(|o| &**o) else { unreachable!() };
        if l.class == "$identity" {
            return Ok(args.first().cloned().unwrap_or(Value::Null));
        }
        match l.class.as_str() {
            "$andThen" => {
                let (f, g) = (l.captured[0].clone(), l.captured[1].clone());
                let r = self.callf(&f, args.clone())?;
                return if l.sam == "accept" { self.callf(&g, args) } else { self.callf(&g, vec![r]) };
            }
            "$pred_negate" => { let r = self.callf(&l.captured[0].clone(), args)?; return Ok(Value::Int((r.int() == 0) as i32)); }
            "$pred_and" => { let r = self.callf(&l.captured[0].clone(), args.clone())?; return if r.int() == 0 { Ok(r) } else { self.callf(&l.captured[1].clone(), args) }; }
            "$pred_or" => { let r = self.callf(&l.captured[0].clone(), args.clone())?; return if r.int() != 0 { Ok(r) } else { self.callf(&l.captured[1].clone(), args) }; }
            "$cmpNat" => return Ok(Value::Int(self.compare(&None, &args[0], &args[1])? )),
            "$cmpRev" => return Ok(Value::Int(-self.compare(&None, &args[0], &args[1])?)),
            "$cmpKey" => {
                let kf = l.captured[0].clone();
                let ka = self.callf(&kf, vec![args[0].clone()])?;
                let kb = self.callf(&kf, vec![args[1].clone()])?;
                return Ok(Value::Int(self.compare(&None, &ka, &kb)?));
            }
            _ => {}
        }
        let mut all = l.captured.clone();
        all.extend(args);
        let (pk, ret) = parse_desc(&l.desc);
        let skip = if l.kind == 6 || l.kind == 8 { 0 } else { 1 };
        for (i, k) in pk.iter().enumerate() {
            if let Some(v) = all.get(i + skip).cloned() {
                if *k != 'L' {
                    all[i + skip] = unbox(&v, *k);
                }
            }
        }
        let r = match l.kind {
            6 => self.invoke_static(&l.class, &l.name, &l.desc, all)?,
            5 | 9 | 7 => {
                let k = if l.kind == 7 { 7 } else { 5 };
                self.invoke(k, &l.class, &l.name, &l.desc, all)?
            }
            8 => {
                let o = new_ref(Obj::Inst { class: l.class.clone(), fields: RefCell::new(HashMap::new()) });
                self.ensure_init(&l.class)?;
                let mut a = vec![o.clone()];
                a.extend(all);
                self.invoke(7, &l.class, "<init>", &l.desc, a)?;
                o
            }
            k => panic!("lambda handle kind {k}"),
        };
        Ok(if l.sam_ret == 'L' && ret != 'L' && ret != 'V' { box_value(r, ret) } else { r })
    }

    fn build_json(&mut self, j: &serde_json::Value) -> Res {
        use serde_json::Value as J;
        let o = |vm: &mut Vm, c: &str| -> Result<Value, Value> {
            vm.ensure_init(c)?;
            Ok(new_ref(Obj::Inst { class: c.to_string(), fields: RefCell::new(HashMap::new()) }))
        };
        match j {
            J::Null => {
                self.ensure_init("com/google/gson/JsonNull")?;
                Ok(self.statics.get(&("com/google/gson/JsonNull".to_string(), "INSTANCE".to_string())).cloned().unwrap_or(Value::Null))
            }
            J::Object(m) => {
                let ob = o(self, "com/google/gson/JsonObject")?;
                self.invoke(7, "com/google/gson/JsonObject", "<init>", "()V", vec![ob.clone()])?;
                for (k, v) in m {
                    let c = self.build_json(v)?;
                    self.invoke(5, "com/google/gson/JsonObject", "add", "(Ljava/lang/String;Lcom/google/gson/JsonElement;)V", vec![ob.clone(), jstr(k.clone()), c])?;
                }
                Ok(ob)
            }
            J::Array(a) => {
                let ob = o(self, "com/google/gson/JsonArray")?;
                self.invoke(7, "com/google/gson/JsonArray", "<init>", "()V", vec![ob.clone()])?;
                for v in a {
                    let c = self.build_json(v)?;
                    self.invoke(5, "com/google/gson/JsonArray", "add", "(Lcom/google/gson/JsonElement;)V", vec![ob.clone(), c])?;
                }
                Ok(ob)
            }
            prim => {
                let ob = o(self, "com/google/gson/JsonPrimitive")?;
                let (d, arg) = match prim {
                    J::String(s) => ("(Ljava/lang/String;)V", jstr(s.clone())),
                    J::Bool(b) => ("(Ljava/lang/Boolean;)V", new_ref(Obj::Boxed("java/lang/Boolean".into(), Value::Int(*b as i32)))),
                    J::Number(n) => ("(Ljava/lang/Number;)V", match n.as_i64() {
                        Some(i) if i >= i32::MIN as i64 && i <= i32::MAX as i64 => new_ref(Obj::Boxed("java/lang/Integer".into(), Value::Int(i as i32))),
                        Some(i) => new_ref(Obj::Boxed("java/lang/Long".into(), Value::Long(i))),
                        None => new_ref(Obj::Boxed("java/lang/Double".into(), Value::Double(n.as_f64().unwrap_or(0.0)))),
                    }),
                    _ => unreachable!(),
                };
                self.invoke(7, "com/google/gson/JsonPrimitive", "<init>", d, vec![ob.clone(), arg])?;
                Ok(ob)
            }
        }
    }

    fn run(&mut self, cls: Rc<Class>, idx: usize, args: Vec<Value>) -> Res {
        self.depth += 1;
        if self.depth > 600 {
            self.depth -= 1;
            panic!("stack too deep in {}.{}", cls.name, cls.methods[idx].name);
        }
        self.stack.push(format!("{}.{}", cls.name, cls.methods[idx].name));
        let r = self.run_inner(&cls, idx, args);
        if let Err(Value::Ref(o)) = &r {
            let key = Rc::as_ptr(o) as *const u8 as usize;
            self.err_stacks.entry(key).or_insert_with(|| self.stack.clone());
        }
        self.stack.pop();
        self.depth -= 1;
        r
    }

    fn run_inner(&mut self, cls: &Rc<Class>, idx: usize, args: Vec<Value>) -> Res {
        let m = &cls.methods[idx];
        let code = m.code.as_ref().unwrap();
        let (pk, ret) = parse_desc(&m.desc);
        let mut locals = vec![Value::Null; (code.max_locals as usize).max(args.len() + 2) + 1];
        let mut slot = 0;
        let mut ai = 0;
        if m.access & 8 == 0 {
            locals[0] = args[0].clone();
            slot = 1;
            ai = 1;
        }
        for k in pk {
            let v = args[ai].clone();
            ai += 1;
            locals[slot] = v;
            slot += if k == 'J' || k == 'D' { 2 } else { 1 };
        }
        let c = &code.code;
        let mut st: Vec<Value> = Vec::with_capacity(16);
        let mut pc: usize = 0;
        macro_rules! pop {
            () => {
                st.pop().expect("stack underflow")
            };
        }
        macro_rules! u2 {
            ($o:expr) => {
                u16::from_be_bytes([c[$o], c[$o + 1]])
            };
        }
        macro_rules! s2 {
            ($o:expr) => {
                i16::from_be_bytes([c[$o], c[$o + 1]])
            };
        }
        loop {
            self.steps += 1;
            if self.steps % 100_000 == 0 {
                let top = self.stack.iter().rev().take(2).cloned().collect::<Vec<_>>().join(" < ");
                *self.prof.entry(top).or_insert(0) += 1;
            }
            let op = c[pc];
            let at = pc;
            let mut thrown: Option<Value> = None;
            match op {
                0x00 => pc += 1,
                0x01 => { st.push(Value::Null); pc += 1 }
                0x02..=0x08 => { st.push(Value::Int(op as i32 - 3)); pc += 1 }
                0x09 | 0x0a => { st.push(Value::Long((op - 9) as i64)); pc += 1 }
                0x0b..=0x0d => { st.push(Value::Float((op - 0x0b) as f32)); pc += 1 }
                0x0e | 0x0f => { st.push(Value::Double((op - 0x0e) as f64)); pc += 1 }
                0x10 => { st.push(Value::Int(c[pc + 1] as i8 as i32)); pc += 2 }
                0x11 => { st.push(Value::Int(s2!(pc + 1) as i32)); pc += 3 }
                0x12 | 0x13 | 0x14 => {
                    let (ix, n) = if op == 0x12 { (c[pc + 1] as u16, 2) } else { (u2!(pc + 1), 3) };
                    pc += n;
                    st.push(match &cls.cp[ix as usize] {
                        Cp::Int(i) => Value::Int(*i),
                        Cp::Float(f) => Value::Float(*f),
                        Cp::Long(l) => Value::Long(*l),
                        Cp::Double(d) => Value::Double(*d),
                        Cp::Str(s) => jstr(cls.utf8(*s)),
                        Cp::Class(_) => new_ref(Obj::Class(cls.class_name(ix).to_string())),
                        other => {
                            self.note(format!("ldc {other:?}"));
                            Value::Null
                        }
                    });
                }
                0x15..=0x19 => { st.push(locals[c[pc + 1] as usize].clone()); pc += 2 }
                0x1a..=0x2d => { st.push(locals[((op - 0x1a) % 4) as usize].clone()); pc += 1 }
                0x2e..=0x35 => {
                    let i = pop!().int();
                    let a = pop!();
                    match a.obj().map(|o| &**o) {
                        Some(Obj::Arr { data, .. }) => {
                            let d = data.borrow();
                            if i < 0 || i as usize >= d.len() {
                                drop(d);
                                thrown = Some(self.exc("java/lang/ArrayIndexOutOfBoundsException", "idx"));
                            } else {
                                st.push(d[i as usize].clone());
                            }
                        }
                        _ => thrown = Some(self.exc("java/lang/NullPointerException", "array")),
                    }
                    pc += 1;
                }
                0x36..=0x3a => { locals[c[pc + 1] as usize] = pop!(); pc += 2 }
                0x3b..=0x4e => { locals[((op - 0x3b) % 4) as usize] = pop!(); pc += 1 }
                0x4f..=0x56 => {
                    let v = pop!();
                    let i = pop!().int();
                    let a = pop!();
                    match a.obj().map(|o| &**o) {
                        Some(Obj::Arr { data, .. }) => {
                            let mut d = data.borrow_mut();
                            if i < 0 || i as usize >= d.len() {
                                drop(d);
                                thrown = Some(self.exc("java/lang/ArrayIndexOutOfBoundsException", "idx"));
                            } else {
                                d[i as usize] = match op {
                                    0x54 => Value::Int(v.int() as i8 as i32),
                                    0x55 => Value::Int(v.int() as u16 as i32),
                                    0x56 => Value::Int(v.int() as i16 as i32),
                                    _ => v,
                                };
                            }
                        }
                        _ => thrown = Some(self.exc("java/lang/NullPointerException", "array")),
                    }
                    pc += 1;
                }
                0x57 => { pop!(); pc += 1 }
                0x58 => { if !pop!().wide() { pop!(); } pc += 1 }
                0x59 => { let v = st.last().unwrap().clone(); st.push(v); pc += 1 }
                0x5a => { let a = pop!(); let b = pop!(); st.push(a.clone()); st.push(b); st.push(a); pc += 1 }
                0x5b => {
                    let a = pop!(); let b = pop!();
                    if b.wide() { st.push(a.clone()); st.push(b); st.push(a); }
                    else { let c3 = pop!(); st.push(a.clone()); st.push(c3); st.push(b); st.push(a); }
                    pc += 1
                }
                0x5c => {
                    let a = pop!();
                    if a.wide() { st.push(a.clone()); st.push(a); }
                    else { let b = pop!(); st.push(b.clone()); st.push(a.clone()); st.push(b); st.push(a); }
                    pc += 1
                }
                0x5d => {
                    let a = pop!();
                    if a.wide() { let b = pop!(); st.push(a.clone()); st.push(b); st.push(a); }
                    else { let b = pop!(); let c3 = pop!(); st.push(b.clone()); st.push(a.clone()); st.push(c3); st.push(b); st.push(a); }
                    pc += 1
                }
                0x5e => panic!("dup2_x2 not supported"),
                0x5f => { let a = pop!(); let b = pop!(); st.push(a); st.push(b); pc += 1 }
                0x60..=0x83 => {
                    let t = (op - 0x60) % 4;
                    let group = (op - 0x60) / 4;
                    if (0x74..=0x77).contains(&op) {
                        let a = pop!();
                        st.push(match t { 0 => Value::Int(a.int().wrapping_neg()), 1 => Value::Long(a.long().wrapping_neg()), 2 => Value::Float(-a.float()), _ => Value::Double(-a.double()) });
                    } else if (0x78..=0x7d).contains(&op) {
                        let n = pop!().int();
                        let a = pop!();
                        let long = op % 2 == 1;
                        st.push(match (op, long) {
                            (0x78, _) => Value::Int(a.int().wrapping_shl(n as u32 & 31)),
                            (0x79, _) => Value::Long(a.long().wrapping_shl(n as u32 & 63)),
                            (0x7a, _) => Value::Int(a.int().wrapping_shr(n as u32 & 31)),
                            (0x7b, _) => Value::Long(a.long().wrapping_shr(n as u32 & 63)),
                            (0x7c, _) => Value::Int(((a.int() as u32) >> (n as u32 & 31)) as i32),
                            _ => Value::Long(((a.long() as u64) >> (n as u32 & 63)) as i64),
                        });
                    } else if op >= 0x7e {
                        let b = pop!(); let a = pop!();
                        let long = op % 2 == 1;
                        st.push(match (op, long) {
                            (0x7e, _) => Value::Int(a.int() & b.int()),
                            (0x7f, _) => Value::Long(a.long() & b.long()),
                            (0x80, _) => Value::Int(a.int() | b.int()),
                            (0x81, _) => Value::Long(a.long() | b.long()),
                            (0x82, _) => Value::Int(a.int() ^ b.int()),
                            _ => Value::Long(a.long() ^ b.long()),
                        });
                    } else {
                        let b = pop!(); let a = pop!();
                        let r = match (group, t) {
                            (0, 0) => Value::Int(a.int().wrapping_add(b.int())),
                            (0, 1) => Value::Long(a.long().wrapping_add(b.long())),
                            (0, 2) => Value::Float(a.float() + b.float()),
                            (0, _) => Value::Double(a.double() + b.double()),
                            (1, 0) => Value::Int(a.int().wrapping_sub(b.int())),
                            (1, 1) => Value::Long(a.long().wrapping_sub(b.long())),
                            (1, 2) => Value::Float(a.float() - b.float()),
                            (1, _) => Value::Double(a.double() - b.double()),
                            (2, 0) => Value::Int(a.int().wrapping_mul(b.int())),
                            (2, 1) => Value::Long(a.long().wrapping_mul(b.long())),
                            (2, 2) => Value::Float(a.float() * b.float()),
                            (2, _) => Value::Double(a.double() * b.double()),
                            (3, 0) => { if b.int() == 0 { thrown = Some(arith_exc(self)); Value::Int(0) } else { Value::Int(a.int().wrapping_div(b.int())) } }
                            (3, 1) => { if b.long() == 0 { thrown = Some(arith_exc(self)); Value::Long(0) } else { Value::Long(a.long().wrapping_div(b.long())) } }
                            (3, 2) => Value::Float(a.float() / b.float()),
                            (3, _) => Value::Double(a.double() / b.double()),
                            (4, 0) => { if b.int() == 0 { thrown = Some(arith_exc(self)); Value::Int(0) } else { Value::Int(a.int().wrapping_rem(b.int())) } }
                            (4, 1) => { if b.long() == 0 { thrown = Some(arith_exc(self)); Value::Long(0) } else { Value::Long(a.long().wrapping_rem(b.long())) } }
                            (4, 2) => Value::Float(a.float() % b.float()),
                            (_, _) => Value::Double(a.double() % b.double()),
                        };
                        st.push(r);
                    }
                    pc += 1;
                }
                0x84 => {
                    let i = c[pc + 1] as usize;
                    locals[i] = Value::Int(locals[i].int().wrapping_add(c[pc + 2] as i8 as i32));
                    pc += 3;
                }
                0x85..=0x93 => {
                    let a = pop!();
                    st.push(match op {
                        0x85 => Value::Long(a.int() as i64),
                        0x86 => Value::Float(a.int() as f32),
                        0x87 => Value::Double(a.int() as f64),
                        0x88 => Value::Int(a.long() as i32),
                        0x89 => Value::Float(a.long() as f32),
                        0x8a => Value::Double(a.long() as f64),
                        0x8b => Value::Int(a.float() as i32),
                        0x8c => Value::Long(a.float() as i64),
                        0x8d => Value::Double(a.float() as f64),
                        0x8e => Value::Int(a.double() as i32),
                        0x8f => Value::Long(a.double() as i64),
                        0x90 => Value::Float(a.double() as f32),
                        0x91 => Value::Int(a.int() as i8 as i32),
                        0x92 => Value::Int(a.int() as u16 as i32),
                        _ => Value::Int(a.int() as i16 as i32),
                    });
                    pc += 1;
                }
                0x94 => { let b = pop!().long(); let a = pop!().long(); st.push(Value::Int((a > b) as i32 - (a < b) as i32)); pc += 1 }
                0x95..=0x98 => {
                    let b = pop!().double(); let a = pop!().double();
                    let nan_high = op == 0x96 || op == 0x98;
                    st.push(Value::Int(if a.is_nan() || b.is_nan() { if nan_high { 1 } else { -1 } } else { (a > b) as i32 - (a < b) as i32 }));
                    pc += 1;
                }
                0x99..=0x9e => {
                    let a = pop!().int();
                    let t = match op { 0x99 => a == 0, 0x9a => a != 0, 0x9b => a < 0, 0x9c => a >= 0, 0x9d => a > 0, _ => a <= 0 };
                    pc = if t { (at as i32 + s2!(pc + 1) as i32) as usize } else { pc + 3 };
                }
                0x9f..=0xa4 => {
                    let b = pop!().int(); let a = pop!().int();
                    let t = match op { 0x9f => a == b, 0xa0 => a != b, 0xa1 => a < b, 0xa2 => a >= b, 0xa3 => a > b, _ => a <= b };
                    pc = if t { (at as i32 + s2!(pc + 1) as i32) as usize } else { pc + 3 };
                }
                0xa5 | 0xa6 => {
                    let b = pop!(); let a = pop!();
                    let same = same_ref(&a, &b);
                    let t = if op == 0xa5 { same } else { !same };
                    pc = if t { (at as i32 + s2!(pc + 1) as i32) as usize } else { pc + 3 };
                }
                0xa7 => pc = (at as i32 + s2!(pc + 1) as i32) as usize,
                0xaa => {
                    let mut p = (pc + 4) & !3;
                    let rd = |p: usize| i32::from_be_bytes(c[p..p + 4].try_into().unwrap());
                    let def = rd(p); let lo = rd(p + 4); let hi = rd(p + 8);
                    let k = pop!().int();
                    p += 12;
                    let off = if k < lo || k > hi { def } else { rd(p + 4 * (k - lo) as usize) };
                    pc = (at as i32 + off) as usize;
                }
                0xab => {
                    let mut p = (pc + 4) & !3;
                    let rd = |p: usize| i32::from_be_bytes(c[p..p + 4].try_into().unwrap());
                    let def = rd(p); let n = rd(p + 4);
                    let k = pop!().int();
                    p += 8;
                    let mut off = def;
                    for i in 0..n as usize {
                        if rd(p + 8 * i) == k { off = rd(p + 8 * i + 4); break; }
                    }
                    pc = (at as i32 + off) as usize;
                }
                0xac..=0xb0 => return Ok(pop!()),
                0xb1 => return Ok(Value::Null),
                0xb2 | 0xb3 => {
                    let (cl, f, d) = cls.member_ref(u2!(pc + 1));
                    let (cl, f, d) = (cl.to_string(), f.to_string(), d.to_string());
                    pc += 3;
                    if let Err(e) = self.ensure_init(&cl) { thrown = Some(e); } else {
                        let owner = self.static_owner(&cl, &f);
                        let key = (owner, f);
                        if op == 0xb2 {
                            let v = match self.statics.get(&key).cloned() {
                                Some(v) => v,
                                None if self.load(&cl).is_none() => { self.note(format!("static {cl}.{}", key.1)); ghost_for(&d) }
                                None => default_for(&d),
                            };
                            st.push(v);
                        } else {
                            let v = pop!();
                            self.statics.insert(key, v);
                        }
                    }
                }
                0xb4 => {
                    let (_, f, d) = cls.member_ref(u2!(pc + 1));
                    let o = pop!();
                    pc += 3;
                    match o.obj().map(|o| &**o) {
                        Some(Obj::Inst { fields, .. }) => st.push(fields.borrow().get(f).cloned().unwrap_or_else(|| default_for(d))),
                        Some(_) => st.push(default_for(d)),
                        None => thrown = Some(self.exc("java/lang/NullPointerException", f)),
                    }
                }
                0xb5 => {
                    let (_, f, _) = cls.member_ref(u2!(pc + 1));
                    let v = pop!();
                    let o = pop!();
                    pc += 3;
                    match o.obj().map(|o| &**o) {
                        Some(Obj::Inst { fields, .. }) => { fields.borrow_mut().insert(f.to_string(), v); }
                        Some(_) => {}
                        None => thrown = Some(self.exc("java/lang/NullPointerException", f)),
                    }
                }
                0xb6..=0xb9 => {
                    let (cl, n, d) = cls.member_ref(u2!(pc + 1));
                    let (cl, n, d) = (cl.to_string(), n.to_string(), d.to_string());
                    pc += if op == 0xb9 { 5 } else { 3 };
                    let (pk, _) = parse_desc(&d);
                    let total = pk.len() + if op == 0xb8 { 0 } else { 1 };
                    let at_ = st.len() - total;
                    let a: Vec<Value> = st.split_off(at_);
                    let kind = match op { 0xb6 => 5, 0xb7 => 7, 0xb8 => 6, _ => 9 };
                    let r = if kind == 6 { self.invoke_static(&cl, &n, &d, a) } else { self.invoke(kind, &cl, &n, &d, a) };
                    match r {
                        Ok(v) => { if !d.ends_with(")V") { st.push(v); } }
                        Err(e) => thrown = Some(e),
                    }
                }
                0xba => {
                    let ix = u2!(pc + 1);
                    pc += 5;
                    match self.indy(cls, ix, &mut st) {
                        Ok(v) => { if let Some(v) = v { st.push(v); } }
                        Err(e) => thrown = Some(e),
                    }
                }
                0xbb => {
                    let n = cls.class_name(u2!(pc + 1)).to_string();
                    pc += 3;
                    match self.ensure_init(&n) {
                        Ok(()) => { let o = self.new_object(&n); st.push(o) }
                        Err(e) => thrown = Some(e),
                    }
                }
                0xbc => {
                    let n = pop!().int();
                    let t = c[pc + 1];
                    pc += 2;
                    let (e, dv) = match t { 4 => ("Z", Value::Int(0)), 5 => ("C", Value::Int(0)), 6 => ("F", Value::Float(0.0)), 7 => ("D", Value::Double(0.0)), 8 => ("B", Value::Int(0)), 9 => ("S", Value::Int(0)), 10 => ("I", Value::Int(0)), _ => ("J", Value::Long(0)) };
                    st.push(new_ref(Obj::Arr { elem: e.into(), data: RefCell::new(vec![dv; n.max(0) as usize]) }));
                }
                0xbd => {
                    let n = pop!().int();
                    let e = format!("L{};", cls.class_name(u2!(pc + 1)));
                    pc += 3;
                    st.push(new_ref(Obj::Arr { elem: e, data: RefCell::new(vec![Value::Null; n.max(0) as usize]) }));
                }
                0xbe => {
                    let a = pop!();
                    pc += 1;
                    match a.obj().map(|o| &**o) {
                        Some(Obj::Arr { data, .. }) => st.push(Value::Int(data.borrow().len() as i32)),
                        _ => thrown = Some(self.exc("java/lang/NullPointerException", "length")),
                    }
                }
                0xbf => {
                    let e = pop!();
                    thrown = Some(if e.is_null() { self.exc("java/lang/NullPointerException", "athrow") } else { e });
                }
                0xc0 => pc += 3,
                0xc1 => {
                    let n = cls.class_name(u2!(pc + 1)).to_string();
                    pc += 3;
                    let v = pop!();
                    let r = self.instance_of(&v, &n);
                    st.push(Value::Int(r as i32));
                }
                0xc2 | 0xc3 => { pop!(); pc += 1 }
                0xc4 => {
                    let o2 = c[pc + 1];
                    let ix = u2!(pc + 2) as usize;
                    match o2 {
                        0x15..=0x19 => { st.push(locals[ix].clone()); pc += 4 }
                        0x36..=0x3a => { locals[ix] = pop!(); pc += 4 }
                        0x84 => { locals[ix] = Value::Int(locals[ix].int().wrapping_add(s2!(pc + 4) as i32)); pc += 6 }
                        _ => panic!("wide {o2:#x}"),
                    }
                }
                0xc5 => {
                    let e = format!("[{}", cls.class_name(u2!(pc + 1)));
                    let dims = c[pc + 3] as usize;
                    pc += 4;
                    let mut sizes: Vec<i32> = (0..dims).map(|_| pop!().int()).collect();
                    sizes.reverse();
                    fn mk(sizes: &[i32], e: &str) -> Value {
                        let n = sizes[0].max(0) as usize;
                        let data = if sizes.len() == 1 { vec![Value::Null; n] } else { (0..n).map(|_| mk(&sizes[1..], &e[1..])).collect() };
                        new_ref(Obj::Arr { elem: e.to_string(), data: RefCell::new(data) })
                    }
                    st.push(mk(&sizes, &e));
                }
                0xc6 | 0xc7 => {
                    let a = pop!();
                    let t = if op == 0xc6 { a.is_null() } else { !a.is_null() };
                    pc = if t { (at as i32 + s2!(pc + 1) as i32) as usize } else { pc + 3 };
                }
                0xc8 => pc = (at as i32 + i32::from_be_bytes(c[pc + 1..pc + 5].try_into().unwrap())) as usize,
                other => panic!("opcode {other:#x} in {}.{}", cls.name, m.name),
            }
            if let Some(e) = thrown {
                let ec = self.class_of(&e);
                let mut target = None;
                for h in &code.handlers {
                    if (h.start as usize) <= at && at < (h.end as usize) {
                        let ok = h.catch == 0 || { let cn = cls.class_name(h.catch).to_string(); self.assignable(&ec, &cn) };
                        if ok { target = Some(h.target as usize); break; }
                    }
                }
                match target {
                    Some(t) => { st.clear(); st.push(e); pc = t; }
                    None => return Err(e),
                }
            }
            let _ = ret;
        }
    }

    fn indy(&mut self, cls: &Rc<Class>, ix: u16, st: &mut Vec<Value>) -> Result<Option<Value>, Value> {
        let Cp::InvokeDynamic(bsm_i, nt) = cls.cp[ix as usize].clone() else { panic!("indy") };
        let (name, desc) = cls.name_type(nt);
        let (name, desc) = (name.to_string(), desc.to_string());
        let (pk, ret) = parse_desc(&desc);
        let at = st.len() - pk.len();
        let caps: Vec<Value> = st.split_off(at);
        let (mh, bargs) = cls.bootstrap[bsm_i as usize].clone();
        let Cp::Handle(_, mref) = cls.cp[mh as usize].clone() else { panic!("bsm") };
        let (bc, bn, _) = cls.member_ref(mref);
        let (bc, bn) = (bc.to_string(), bn.to_string());
        match (bc.as_str(), bn.as_str()) {
            ("java/lang/invoke/LambdaMetafactory", _) => {
                let Cp::MethodType(smt) = cls.cp[bargs[0] as usize] else { panic!("smt") };
                let (_, sam_ret) = parse_desc(cls.utf8(smt));
                let Cp::Handle(kind, hr) = cls.cp[bargs[1] as usize].clone() else { panic!("impl") };
                let (ic, inm, idesc) = cls.member_ref(hr);
                let iface = desc[desc.rfind(')').unwrap() + 2..desc.len() - 1].to_string();
                Ok(Some(new_ref(Obj::Lambda(Lambda {
                    iface, sam: name, sam_ret, kind, class: ic.to_string(), name: inm.to_string(),
                    desc: idesc.to_string(), captured: caps,
                }))))
            }
            ("java/lang/invoke/StringConcatFactory", _) => {
                let recipe = if bn == "makeConcatWithConstants" {
                    match &cls.cp[bargs[0] as usize] { Cp::Str(s) => cls.utf8(*s).to_string(), _ => String::new() }
                } else { "\u{1}".repeat(pk.len()) };
                let mut out = String::new();
                let mut ai = 0;
                let mut ci = 1;
                let desc_args: Vec<char> = {
                    let b = desc.as_bytes();
                    let mut v = vec![];
                    let mut i = 1;
                    while b[i] != b')' {
                        v.push(b[i] as char);
                        if b[i] == b'L' { while b[i] != b';' { i += 1; } }
                        if b[i] == b'[' { while b[i] == b'[' { i += 1; } if b[i] == b'L' { while b[i] != b';' { i += 1; } } }
                        i += 1;
                    }
                    v
                };
                for ch in recipe.chars() {
                    match ch {
                        '\u{1}' => { out.push_str(&self.show(&caps[ai], desc_args[ai])); ai += 1; }
                        '\u{2}' => {
                            if let Some(&cx) = bargs.get(ci) {
                                if let Cp::Str(s) = &cls.cp[cx as usize] { out.push_str(cls.utf8(*s)); }
                            }
                            ci += 1;
                        }
                        c => out.push(c),
                    }
                }
                Ok(Some(jstr(out)))
            }
            ("java/lang/runtime/ObjectMethods", _) => {
                let names = match &cls.cp[bargs[1] as usize] { Cp::Str(s) => cls.utf8(*s).to_string(), _ => String::new() };
                Ok(Some(self.record_op(&name, &names, &caps)))
            }
            _ => {
                self.note(format!("indy {bc}.{bn}"));
                Ok(if ret == 'V' { None } else { Some(default_for(&ret.to_string())) })
            }
        }
    }
}

fn same_ref(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Ref(x), Value::Ref(y)) => Rc::ptr_eq(x, y),
        (Value::Int(x), Value::Int(y)) => x == y,
        _ => false,
    }
}

pub fn unbox(v: &Value, k: char) -> Value {
    match v {
        Value::Ref(o) => match &**o {
            Obj::Boxed(_, inner) => match k {
                'J' => Value::Long(inner.long()),
                'F' => Value::Float(inner.float()),
                'D' => Value::Double(inner.double()),
                _ => Value::Int(inner.int()),
            },
            _ => v.clone(),
        },
        _ => v.clone(),
    }
}

pub fn box_value(v: Value, k: char) -> Value {
    let cn = match k {
        'I' | 'B' | 'S' => "java/lang/Integer",
        'Z' => "java/lang/Boolean",
        'C' => "java/lang/Character",
        'J' => "java/lang/Long",
        'F' => "java/lang/Float",
        'D' => "java/lang/Double",
        _ => return v,
    };
    new_ref(Obj::Boxed(cn.into(), v))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).expect("usage: jvm-spike <client.jar> <Class> [out-dir]").clone();
    let target = args.get(2).cloned().unwrap_or("net/minecraft/world/level/block/Blocks".into());
    let out = args.get(3).cloned();
    let child = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || {
            let t0 = std::time::Instant::now();
            let mut vm = Vm::new(&jar);
            // `Class#method;Class#method` runs static methods in order; a bare class name just initialises it.
            let mut res = Ok(());
            for step in target.split(';') {
                let r = match step.split_once('#') {
                    Some((c, mth)) => vm.invoke_static(c, mth, "()V", vec![]).map(|_| ()),
                    None => vm.ensure_init(step),
                };
                if r.is_err() {
                    res = r;
                    break;
                }
            }
            println!("steps: {} in {:.1}s", vm.steps, t0.elapsed().as_secs_f32());
            match res {
                Ok(()) => println!("RESULT: {target} static init finished"),
                Err(ref e) => {
                    let c = vm.class_of(e);
                    let msg = match e.obj().map(|o| &**o) {
                        Some(Obj::Inst { fields, .. }) => fields.borrow().get("message").and_then(|m| m.string().map(String::from)),
                        _ => None,
                    };
                    println!("RESULT: stopped by exception {c}: {msg:?}");
                }
            }
            let final_stack = match &res { Err(Value::Ref(o)) => vm.err_stacks.get(&(Rc::as_ptr(o) as *const u8 as usize)).cloned(), _ => None };
            if let Some(st) = &final_stack {
                println!("call stack at the first exception (outer to inner):");
                for f in st.iter().rev().take(14).rev() {
                    println!("    {f}");
                }
            }
            let mut pf: Vec<_> = vm.prof.iter().collect();
            pf.sort_by(|a, b| b.1.cmp(a.1));
            println!("where the steps went (samples, innermost < caller):");
            for (k, v) in pf.iter().take(10) {
                println!("  {v:>6}  {k}");
            }
            println!("blocks registered: {}", vm.registered.len());
            let mut un: Vec<_> = vm.unresolved.iter().collect();
            un.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            println!("unresolved library/JDK calls (distinct): {}", un.len());
            for (k, v) in un.iter().take(80) {
                println!("  {v:>6}  {k}");
            }
            if let Some(dir) = out {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(format!("{dir}/blocks.txt"), vm.registered.join("\n")).unwrap();
                let all: Vec<String> = un.iter().map(|(k, v)| format!("{v}\t{k}")).collect();
                std::fs::write(format!("{dir}/unresolved.txt"), all.join("\n")).unwrap();
            }
        })
        .unwrap();
    if child.join().is_err() {
        println!("RESULT: interpreter panicked (see message above)");
    }
}
