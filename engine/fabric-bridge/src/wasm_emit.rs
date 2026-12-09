//! Ahead-of-time (AOT) JVM bytecode to WebAssembly (`.wasm`) binary emitter.

use thiserror::Error;

use crate::classfile::JvmMethod;

/// Errors emitted during AOT bytecode-to-WASM compilation.
#[derive(Debug, Error)]
pub enum WasmEmitError {
    #[error("unsupported method descriptor: {0}")]
    UnsupportedDescriptor(String),
    #[error("unsupported JVM opcode 0x{0:02X} in method {1}")]
    UnsupportedOpcode(u8, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValType {
    I32 = 0x7F,
}

struct MethodSignature {
    params: Vec<ValType>,
    results: Vec<ValType>,
}

fn parse_descriptor(desc: &str) -> Result<MethodSignature, WasmEmitError> {
    let open = desc
        .find('(')
        .ok_or_else(|| WasmEmitError::UnsupportedDescriptor(desc.to_string()))?;
    let close = desc
        .find(')')
        .ok_or_else(|| WasmEmitError::UnsupportedDescriptor(desc.to_string()))?;
    let param_str = &desc[open + 1..close];
    let ret_str = &desc[close + 1..];

    let mut params = Vec::new();
    for ch in param_str.chars() {
        match ch {
            'I' | 'Z' | 'B' | 'S' | 'C' => params.push(ValType::I32),
            _ => return Err(WasmEmitError::UnsupportedDescriptor(desc.to_string())),
        }
    }

    let results = match ret_str {
        "V" => Vec::new(),
        "I" | "Z" | "B" | "S" | "C" => vec![ValType::I32],
        _ => return Err(WasmEmitError::UnsupportedDescriptor(desc.to_string())),
    };

    Ok(MethodSignature { params, results })
}

fn push_uleb128(buf: &mut Vec<u8>, mut val: u32) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if val == 0 {
            break;
        }
    }
}

fn push_sleb128(buf: &mut Vec<u8>, mut val: i32) {
    loop {
        let byte = (val & 0x7F) as u8;
        val >>= 7;
        let done = (val == 0 && (byte & 0x40) == 0) || (val == -1 && (byte & 0x40) != 0);
        if done {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
}

fn push_section(wasm: &mut Vec<u8>, section_id: u8, payload: &[u8]) {
    wasm.push(section_id);
    push_uleb128(wasm, payload.len() as u32);
    wasm.extend_from_slice(payload);
}

fn translate_bytecode(method: &JvmMethod) -> Result<Vec<u8>, WasmEmitError> {
    let code = &method.code;
    let mut out = Vec::new();
    let mut pc = 0usize;

    while pc < code.len() {
        let op = code[pc];
        pc += 1;
        match op {
            0x00 => out.push(0x01), // nop
            0x02..=0x08 => {
                // iconst_m1 .. iconst_5
                let val = (op as i32) - 3;
                out.push(0x41); // i32.const
                push_sleb128(&mut out, val);
            }
            0x10 => {
                // bipush
                let val = *code.get(pc).ok_or(WasmEmitError::UnsupportedOpcode(op, method.name.clone()))? as i8 as i32;
                pc += 1;
                out.push(0x41);
                push_sleb128(&mut out, val);
            }
            0x11 => {
                // sipush
                let hi = *code.get(pc).ok_or(WasmEmitError::UnsupportedOpcode(op, method.name.clone()))?;
                let lo = *code.get(pc + 1).ok_or(WasmEmitError::UnsupportedOpcode(op, method.name.clone()))?;
                pc += 2;
                let val = i16::from_be_bytes([hi, lo]) as i32;
                out.push(0x41);
                push_sleb128(&mut out, val);
            }
            0x15 => {
                // iload idx
                let idx = *code.get(pc).ok_or(WasmEmitError::UnsupportedOpcode(op, method.name.clone()))?;
                pc += 1;
                out.push(0x20); // local.get
                push_uleb128(&mut out, idx as u32);
            }
            0x1A..=0x1D => {
                // iload_0..3
                out.push(0x20);
                push_uleb128(&mut out, (op - 0x1A) as u32);
            }
            0x36 => {
                // istore idx
                let idx = *code.get(pc).ok_or(WasmEmitError::UnsupportedOpcode(op, method.name.clone()))?;
                pc += 1;
                out.push(0x21); // local.set
                push_uleb128(&mut out, idx as u32);
            }
            0x3B..=0x3E => {
                // istore_0..3
                out.push(0x21);
                push_uleb128(&mut out, (op - 0x3B) as u32);
            }
            0x57 => out.push(0x1A), // pop -> drop
            0x60 => out.push(0x6A), // iadd -> i32.add
            0x64 => out.push(0x6B), // isub -> i32.sub
            0x68 => out.push(0x6C), // imul -> i32.mul
            0x6C => out.push(0x6D), // idiv -> i32.div_s
            0x70 => out.push(0x6F), // irem -> i32.rem_s
            0x74 => {
                // ineg -> i32.const -1; i32.mul
                out.push(0x41);
                push_sleb128(&mut out, -1);
                out.push(0x6C);
            }
            0x7E => out.push(0x71), // iand -> i32.and
            0x80 => out.push(0x72), // ior -> i32.or
            0x82 => out.push(0x73), // ixor -> i32.xor
            0xAC | 0xB1 => out.push(0x0F), // ireturn / return -> return
            other => return Err(WasmEmitError::UnsupportedOpcode(other, method.name.clone())),
        }
    }

    out.push(0x0B); // end
    Ok(out)
}

/// Compiles a slice of `(export_name, &JvmMethod)` pairs into a standalone `.wasm` module.
pub fn compile_methods_to_wasm(methods: &[(&str, &JvmMethod)]) -> Result<Vec<u8>, WasmEmitError> {
    let mut type_sec = Vec::new();
    let mut func_sec = Vec::new();
    let mut export_sec = Vec::new();
    let mut code_sec = Vec::new();

    push_uleb128(&mut type_sec, methods.len() as u32);
    push_uleb128(&mut func_sec, methods.len() as u32);
    push_uleb128(&mut export_sec, methods.len() as u32);
    push_uleb128(&mut code_sec, methods.len() as u32);

    for (idx, (export_name, method)) in methods.iter().enumerate() {
        let sig = parse_descriptor(&method.descriptor)?;

        // Type entry: 0x60 (func) + params + results
        type_sec.push(0x60);
        push_uleb128(&mut type_sec, sig.params.len() as u32);
        for p in &sig.params {
            type_sec.push(*p as u8);
        }
        push_uleb128(&mut type_sec, sig.results.len() as u32);
        for r in &sig.results {
            type_sec.push(*r as u8);
        }

        // Function section: type index
        push_uleb128(&mut func_sec, idx as u32);

        // Export section: name + kind(0x00=func) + func_idx
        push_uleb128(&mut export_sec, export_name.len() as u32);
        export_sec.extend_from_slice(export_name.as_bytes());
        export_sec.push(0x00);
        push_uleb128(&mut export_sec, idx as u32);

        // Code body: local declarations + translated instructions
        let extra_locals = method.max_locals.saturating_sub(sig.params.len() as u16);
        let mut body = Vec::new();
        if extra_locals > 0 {
            push_uleb128(&mut body, 1);
            push_uleb128(&mut body, extra_locals as u32);
            body.push(ValType::I32 as u8);
        } else {
            push_uleb128(&mut body, 0);
        }
        let instrs = translate_bytecode(method)?;
        body.extend_from_slice(&instrs);

        push_uleb128(&mut code_sec, body.len() as u32);
        code_sec.extend_from_slice(&body);
    }

    let mut wasm = Vec::from(*b"\0asm\x01\0\0\0");
    push_section(&mut wasm, 1, &type_sec);
    push_section(&mut wasm, 3, &func_sec);
    push_section(&mut wasm, 7, &export_sec);
    push_section(&mut wasm, 10, &code_sec);

    Ok(wasm)
}
