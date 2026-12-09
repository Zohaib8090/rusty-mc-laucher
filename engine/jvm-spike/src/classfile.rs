//! Minimal Java class-file reader (constant pool, fields, methods, Code, BootstrapMethods).

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum Cp {
    Empty,
    Utf8(String),
    Int(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    Class(u16),
    Str(u16),
    Field(u16, u16),
    Method(u16, u16),
    IMethod(u16, u16),
    NameType(u16, u16),
    Handle(u8, u16),
    MethodType(u16),
    Dynamic(u16, u16),
    InvokeDynamic(u16, u16),
}

#[derive(Debug, Clone)]
pub struct Handler {
    pub start: u16,
    pub end: u16,
    pub target: u16,
    pub catch: u16,
}

#[derive(Debug, Clone)]
pub struct Code {
    pub max_locals: u16,
    pub code: Vec<u8>,
    pub handlers: Vec<Handler>,
}

#[derive(Debug, Clone)]
pub struct Method {
    pub name: String,
    pub desc: String,
    pub access: u16,
    pub code: Option<Code>,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub desc: String,
    pub access: u16,
    pub constant: Option<u16>,
}

#[derive(Debug)]
pub struct Class {
    pub name: String,
    pub super_name: Option<String>,
    pub interfaces: Vec<String>,
    pub access: u16,
    pub cp: Vec<Cp>,
    pub fields: Vec<Field>,
    pub methods: Vec<Method>,
    pub bootstrap: Vec<(u16, Vec<u16>)>,
    pub method_index: HashMap<(String, String), usize>,
}

struct R<'a> {
    d: &'a [u8],
    p: usize,
}

impl R<'_> {
    fn u1(&mut self) -> u8 {
        let v = self.d[self.p];
        self.p += 1;
        v
    }
    fn u2(&mut self) -> u16 {
        let v = u16::from_be_bytes([self.d[self.p], self.d[self.p + 1]]);
        self.p += 2;
        v
    }
    fn u4(&mut self) -> u32 {
        let v = u32::from_be_bytes(self.d[self.p..self.p + 4].try_into().unwrap());
        self.p += 4;
        v
    }
    fn bytes(&mut self, n: usize) -> &[u8] {
        let s = &self.d[self.p..self.p + n];
        self.p += n;
        s
    }
}

impl Class {
    pub fn utf8(&self, i: u16) -> &str {
        match &self.cp[i as usize] {
            Cp::Utf8(s) => s,
            other => panic!("expected utf8 at {i}, got {other:?}"),
        }
    }
    pub fn class_name(&self, i: u16) -> &str {
        match &self.cp[i as usize] {
            Cp::Class(n) => self.utf8(*n),
            other => panic!("expected class at {i}, got {other:?}"),
        }
    }
    pub fn name_type(&self, i: u16) -> (&str, &str) {
        match &self.cp[i as usize] {
            Cp::NameType(n, t) => (self.utf8(*n), self.utf8(*t)),
            other => panic!("expected name/type at {i}, got {other:?}"),
        }
    }
    /// (class, name, descriptor) of a field or method reference.
    pub fn member_ref(&self, i: u16) -> (&str, &str, &str) {
        match &self.cp[i as usize] {
            Cp::Field(c, nt) | Cp::Method(c, nt) | Cp::IMethod(c, nt) => {
                let (n, d) = self.name_type(*nt);
                (self.class_name(*c), n, d)
            }
            other => panic!("expected member ref at {i}, got {other:?}"),
        }
    }
    pub fn find_method(&self, name: &str, desc: &str) -> Option<&Method> {
        self.method_index
            .get(&(name.to_string(), desc.to_string()))
            .map(|&i| &self.methods[i])
    }
}

pub fn parse(data: &[u8]) -> Class {
    let mut r = R { d: data, p: 8 };
    let n = r.u2() as usize;
    let mut cp = vec![Cp::Empty; n];
    let mut i = 1;
    while i < n {
        let tag = r.u1();
        let at = i;
        let entry = match tag {
            1 => {
                let l = r.u2() as usize;
                Cp::Utf8(String::from_utf8_lossy(r.bytes(l)).into_owned())
            }
            3 => Cp::Int(r.u4() as i32),
            4 => Cp::Float(f32::from_bits(r.u4())),
            5 => {
                let h = r.u4() as u64;
                let l = r.u4() as u64;
                i += 1;
                Cp::Long(((h << 32) | l) as i64)
            }
            6 => {
                let h = r.u4() as u64;
                let l = r.u4() as u64;
                i += 1;
                Cp::Double(f64::from_bits((h << 32) | l))
            }
            7 => Cp::Class(r.u2()),
            8 => Cp::Str(r.u2()),
            9 => Cp::Field(r.u2(), r.u2()),
            10 => Cp::Method(r.u2(), r.u2()),
            11 => Cp::IMethod(r.u2(), r.u2()),
            12 => Cp::NameType(r.u2(), r.u2()),
            15 => Cp::Handle(r.u1(), r.u2()),
            16 => Cp::MethodType(r.u2()),
            17 => Cp::Dynamic(r.u2(), r.u2()),
            18 => Cp::InvokeDynamic(r.u2(), r.u2()),
            19 | 20 => {
                r.u2();
                Cp::Empty
            }
            t => panic!("bad constant pool tag {t}"),
        };
        cp[at] = entry;
        i += 1;
    }
    let mut c = Class {
        name: String::new(),
        super_name: None,
        interfaces: vec![],
        access: 0,
        cp,
        fields: vec![],
        methods: vec![],
        bootstrap: vec![],
        method_index: HashMap::new(),
    };
    c.access = r.u2();
    let this = r.u2();
    c.name = c.class_name(this).to_string();
    let sup = r.u2();
    if sup != 0 {
        c.super_name = Some(c.class_name(sup).to_string());
    }
    for _ in 0..r.u2() {
        let ix = r.u2();
        let nm = c.class_name(ix).to_string();
        c.interfaces.push(nm);
    }
    for _ in 0..r.u2() {
        let access = r.u2();
        let name = c.utf8(r.u2()).to_string();
        let desc = c.utf8(r.u2()).to_string();
        let mut constant = None;
        for _ in 0..r.u2() {
            let an = c.utf8(r.u2()).to_string();
            let len = r.u4() as usize;
            if an == "ConstantValue" {
                constant = Some(u16::from_be_bytes([r.d[r.p], r.d[r.p + 1]]));
            }
            r.p += len;
        }
        c.fields.push(Field { name, desc, access, constant });
    }
    for _ in 0..r.u2() {
        let access = r.u2();
        let name = c.utf8(r.u2()).to_string();
        let desc = c.utf8(r.u2()).to_string();
        let mut code = None;
        for _ in 0..r.u2() {
            let an = c.utf8(r.u2()).to_string();
            let len = r.u4() as usize;
            let end = r.p + len;
            if an == "Code" {
                r.u2();
                let max_locals = r.u2();
                let cl = r.u4() as usize;
                let bytes = r.bytes(cl).to_vec();
                let mut handlers = vec![];
                for _ in 0..r.u2() {
                    handlers.push(Handler {
                        start: r.u2(),
                        end: r.u2(),
                        target: r.u2(),
                        catch: r.u2(),
                    });
                }
                code = Some(Code { max_locals, code: bytes, handlers });
            }
            r.p = end;
        }
        let idx = c.methods.len();
        c.method_index.insert((name.clone(), desc.clone()), idx);
        c.methods.push(Method { name, desc, access, code });
    }
    for _ in 0..r.u2() {
        let an = c.utf8(r.u2()).to_string();
        let len = r.u4() as usize;
        let end = r.p + len;
        if an == "BootstrapMethods" {
            for _ in 0..r.u2() {
                let mh = r.u2();
                let mut args = vec![];
                for _ in 0..r.u2() {
                    args.push(r.u2());
                }
                c.bootstrap.push((mh, args));
            }
        }
        r.p = end;
    }
    c
}
