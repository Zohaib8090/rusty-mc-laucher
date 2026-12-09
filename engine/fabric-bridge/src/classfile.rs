//! Minimal JVM `.class` binary parser for AOT method extraction.

use thiserror::Error;

const CLASS_MAGIC: u32 = 0xCAFE_BABE;

/// Errors returned when parsing a JVM `.class` file.
#[derive(Debug, Error)]
pub enum ClassParseError {
    #[error("unexpected end of class file")]
    UnexpectedEof,
    #[error("invalid class magic: 0x{0:08X}")]
    InvalidMagic(u32),
    #[error("unsupported constant pool tag: {0}")]
    UnsupportedConstantTag(u8),
    #[error("invalid constant pool index: {0}")]
    InvalidConstantIndex(u16),
    #[error("invalid UTF-8 in constant pool")]
    InvalidUtf8,
}

#[derive(Debug, Clone)]
enum CpEntry {
    Empty,
    Utf8(String),
    Class(u16),
    NameAndType,
    Ref,
    String,
    Numeric4,
    Numeric8,
    MethodHandle,
    MethodType,
    Dynamic,
}

/// Parsed JVM method with its `Code` attribute bytecode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JvmMethod {
    pub access_flags: u16,
    pub name: String,
    pub descriptor: String,
    pub max_stack: u16,
    pub max_locals: u16,
    pub code: Vec<u8>,
}

/// Parsed JVM class representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JvmClass {
    pub major_version: u16,
    pub minor_version: u16,
    pub this_class: String,
    pub methods: Vec<JvmMethod>,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_u8(&mut self) -> Result<u8, ClassParseError> {
        let b = *self.data.get(self.pos).ok_or(ClassParseError::UnexpectedEof)?;
        self.pos += 1;
        Ok(b)
    }

    fn read_u16(&mut self) -> Result<u16, ClassParseError> {
        let bytes = self
            .data
            .get(self.pos..self.pos + 2)
            .ok_or(ClassParseError::UnexpectedEof)?;
        self.pos += 2;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, ClassParseError> {
        let bytes = self
            .data
            .get(self.pos..self.pos + 4)
            .ok_or(ClassParseError::UnexpectedEof)?;
        self.pos += 4;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], ClassParseError> {
        let slice = self
            .data
            .get(self.pos..self.pos + len)
            .ok_or(ClassParseError::UnexpectedEof)?;
        self.pos += len;
        Ok(slice)
    }
}

fn cp_utf8(cp: &[CpEntry], idx: u16) -> Result<String, ClassParseError> {
    match cp.get(idx as usize) {
        Some(CpEntry::Utf8(s)) => Ok(s.clone()),
        _ => Err(ClassParseError::InvalidConstantIndex(idx)),
    }
}

fn cp_class_name(cp: &[CpEntry], idx: u16) -> Result<String, ClassParseError> {
    match cp.get(idx as usize) {
        Some(CpEntry::Class(name_idx)) => cp_utf8(cp, *name_idx),
        _ => Err(ClassParseError::InvalidConstantIndex(idx)),
    }
}

fn skip_attributes(cur: &mut Cursor<'_>) -> Result<(), ClassParseError> {
    let count = cur.read_u16()?;
    for _ in 0..count {
        let _name_idx = cur.read_u16()?;
        let len = cur.read_u32()? as usize;
        cur.read_bytes(len)?;
    }
    Ok(())
}

/// Parses a JVM `.class` byte slice into a `JvmClass`.
pub fn parse_class(bytes: &[u8]) -> Result<JvmClass, ClassParseError> {
    let mut cur = Cursor::new(bytes);
    let magic = cur.read_u32()?;
    if magic != CLASS_MAGIC {
        return Err(ClassParseError::InvalidMagic(magic));
    }

    let minor_version = cur.read_u16()?;
    let major_version = cur.read_u16()?;

    let cp_count = cur.read_u16()? as usize;
    let mut cp = vec![CpEntry::Empty; cp_count];
    let mut i = 1;
    while i < cp_count {
        let tag = cur.read_u8()?;
        let entry = match tag {
            1 => {
                let len = cur.read_u16()? as usize;
                let raw = cur.read_bytes(len)?;
                let s = std::str::from_utf8(raw).map_err(|_| ClassParseError::InvalidUtf8)?;
                CpEntry::Utf8(s.to_string())
            }
            3 | 4 => {
                cur.read_bytes(4)?;
                CpEntry::Numeric4
            }
            5 | 6 => {
                cur.read_bytes(8)?;
                cp[i] = CpEntry::Numeric8;
                i += 2;
                continue;
            }
            7 => CpEntry::Class(cur.read_u16()?),
            8 => {
                cur.read_bytes(2)?;
                CpEntry::String
            }
            9 | 10 | 11 => {
                cur.read_bytes(4)?;
                CpEntry::Ref
            }
            12 => {
                cur.read_bytes(4)?;
                CpEntry::NameAndType
            }
            15 => {
                cur.read_bytes(3)?;
                CpEntry::MethodHandle
            }
            16 => {
                cur.read_bytes(2)?;
                CpEntry::MethodType
            }
            17 | 18 => {
                cur.read_bytes(4)?;
                CpEntry::Dynamic
            }
            19 | 20 => {
                cur.read_bytes(2)?;
                CpEntry::Class(0)
            }
            other => return Err(ClassParseError::UnsupportedConstantTag(other)),
        };
        cp[i] = entry;
        i += 1;
    }

    let _access_flags = cur.read_u16()?;
    let this_class_idx = cur.read_u16()?;
    let _super_class_idx = cur.read_u16()?;
    let this_class = cp_class_name(&cp, this_class_idx)?;

    let interfaces_count = cur.read_u16()? as usize;
    cur.read_bytes(interfaces_count * 2)?;

    let fields_count = cur.read_u16()?;
    for _ in 0..fields_count {
        cur.read_bytes(6)?;
        skip_attributes(&mut cur)?;
    }

    let methods_count = cur.read_u16()?;
    let mut methods = Vec::with_capacity(methods_count as usize);
    for _ in 0..methods_count {
        let access_flags = cur.read_u16()?;
        let name_idx = cur.read_u16()?;
        let desc_idx = cur.read_u16()?;
        let name = cp_utf8(&cp, name_idx)?;
        let descriptor = cp_utf8(&cp, desc_idx)?;

        let attr_count = cur.read_u16()?;
        let mut max_stack = 0;
        let mut max_locals = 0;
        let mut code = Vec::new();

        for _ in 0..attr_count {
            let attr_name_idx = cur.read_u16()?;
            let attr_len = cur.read_u32()? as usize;
            let attr_name = cp_utf8(&cp, attr_name_idx)?;
            if attr_name == "Code" {
                max_stack = cur.read_u16()?;
                max_locals = cur.read_u16()?;
                let code_len = cur.read_u32()? as usize;
                code = cur.read_bytes(code_len)?.to_vec();
                let remaining = attr_len.saturating_sub(8 + code_len);
                cur.read_bytes(remaining)?;
            } else {
                cur.read_bytes(attr_len)?;
            }
        }

        methods.push(JvmMethod {
            access_flags,
            name,
            descriptor,
            max_stack,
            max_locals,
            code,
        });
    }

    Ok(JvmClass {
        major_version,
        minor_version,
        this_class,
        methods,
    })
}
