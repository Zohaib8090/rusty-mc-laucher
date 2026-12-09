//! Embedded `wasmi` host executing AOT-converted Fabric mods against `mc-core`.

use std::collections::HashMap;

use mc_core::World;
use thiserror::Error;
use wasmi::{Engine, Instance, Linker, Module, Store};

/// Errors returned while loading or executing WASM mod modules.
#[derive(Debug, Error)]
pub enum WasmRuntimeError {
    #[error("failed to load or instantiate WASM module: {0}")]
    Wasmi(#[from] wasmi::Error),
    #[error("mod '{0}' is not loaded")]
    ModNotFound(String),
}

/// Host runtime managing loaded WASM mod modules via `wasmi`.
pub struct WasmHost {
    engine: Engine,
    store: Store<()>,
    instances: HashMap<String, Instance>,
}

impl Default for WasmHost {
    fn default() -> Self {
        Self::new()
    }
}

impl WasmHost {
    /// Creates a new embedded `wasmi` mod host.
    pub fn new() -> Self {
        let engine = Engine::default();
        let store = Store::new(&engine, ());
        Self {
            engine,
            store,
            instances: HashMap::new(),
        }
    }

    /// Loads and instantiates a compiled `.wasm` mod module under `mod_id`.
    pub fn load_wasm_module(
        &mut self,
        mod_id: impl Into<String>,
        wasm_bytes: &[u8],
    ) -> Result<(), WasmRuntimeError> {
        let module = Module::new(&self.engine, wasm_bytes)?;
        let linker = Linker::<()>::new(&self.engine);
        let instance = linker
            .instantiate(&mut self.store, &module)?
            .start(&mut self.store)?;
        self.instances.insert(mod_id.into(), instance);
        Ok(())
    }

    /// Returns the number of loaded mod modules.
    pub fn mod_count(&self) -> usize {
        self.instances.len()
    }

    /// Calls an exported `(i32, i32) -> i32` function on a loaded mod module.
    pub fn call_i32_binary(
        &mut self,
        mod_id: &str,
        export_name: &str,
        lhs: i32,
        rhs: i32,
    ) -> Result<i32, WasmRuntimeError> {
        let instance = self
            .instances
            .get(mod_id)
            .ok_or_else(|| WasmRuntimeError::ModNotFound(mod_id.to_string()))?;
        let func = instance.get_typed_func::<(i32, i32), i32>(&self.store, export_name)?;
        Ok(func.call(&mut self.store, (lhs, rhs))?)
    }

    /// Invokes mod initialization hooks against the `mc-core` world.
    pub fn initialize_mods(&mut self, _world: &mut World) -> usize {
        for instance in self.instances.values() {
            if let Ok(init_fn) = instance.get_typed_func::<(), ()>(&self.store, "on_initialize") {
                let _ = init_fn.call(&mut self.store, ());
            }
        }
        self.instances.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fabric_bridge::classfile::JvmMethod;
    use fabric_bridge::wasm_emit::compile_methods_to_wasm;

    #[test]
    fn executes_aot_compiled_java_method_in_wasmi() {
        // Java: public static int add(int a, int b) { return a + b; }
        let method = JvmMethod {
            access_flags: 0x0009,
            name: "add".to_string(),
            descriptor: "(II)I".to_string(),
            max_stack: 2,
            max_locals: 2,
            code: vec![0x1A, 0x1B, 0x60, 0xAC], // iload_0, iload_1, iadd, ireturn
        };

        let wasm = compile_methods_to_wasm(&[("add", &method)]).unwrap();

        let mut host = WasmHost::new();
        host.load_wasm_module("example-mod", &wasm).unwrap();
        assert_eq!(host.mod_count(), 1);

        let sum = host.call_i32_binary("example-mod", "add", 19, 23).unwrap();
        assert_eq!(sum, 42);
    }
}
