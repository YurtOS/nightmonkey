//! Mirror of the engine's `NightLayoutDescriptor`. The field list is generated
//! from NightRegistration.h at build time; values are read out of the guest
//! memory at the descriptor address recorded in the registration block.

use crate::mem::MemAccess;
use anyhow::{bail, Result};

include!(concat!(env!("OUT_DIR"), "/layout_fields.rs"));

pub struct Layout {
    fields: Vec<u32>,
}

impl Layout {
    pub fn read(mem: &impl MemAccess, descriptor_addr: u32) -> Result<Layout> {
        let abi = mem.read_u32(descriptor_addr)?;
        if abi != ABI_VERSION {
            bail!("layout descriptor ABI version {abi}, reader expects {ABI_VERSION}");
        }
        let num_fields = mem.read_u32(descriptor_addr + 8)? as usize;
        if num_fields != FIELD_COUNT {
            bail!("layout descriptor has {num_fields} fields, reader expects {FIELD_COUNT}");
        }
        let mut fields = Vec::with_capacity(num_fields);
        for i in 0..num_fields {
            fields.push(mem.read_u32(descriptor_addr + 12 + 4 * i as u32)?);
        }
        // The compiler bakes engine layout per engine version; a snapshot from
        // another engine's shell would be compiled with the wrong constants.
        let engine = fields[Field::engineFf as usize];
        let built_for = night_compiler::opcodes::ENGINE_VERSION;
        if format!("ff{engine}") != built_for {
            bail!("the snapshot is from an ff{engine} engine, this tool is built for {built_for}");
        }
        Ok(Layout { fields })
    }

    #[inline]
    pub fn get(&self, f: Field) -> u32 {
        self.fields[f as u32 as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::SliceMem;

    /// A descriptor image: the ABI version, an unused word, the field count,
    /// then the fields (all zero but `engine_ff`).
    fn descriptor(engine_ff: u32) -> Vec<u8> {
        let mut words = vec![ABI_VERSION, 0, FIELD_COUNT as u32];
        let mut fields = vec![0u32; FIELD_COUNT];
        fields[Field::engineFf as usize] = engine_ff;
        words.extend(fields);
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// The engine version this reader was built for (`ff161` -> 161).
    fn built_for() -> u32 {
        night_compiler::opcodes::ENGINE_VERSION
            .strip_prefix("ff")
            .and_then(|v| v.parse().ok())
            .expect("ENGINE_VERSION is ff<major>")
    }

    #[test]
    fn a_descriptor_from_this_engine_is_read() {
        let image = descriptor(built_for());
        let layout = Layout::read(&SliceMem(&image), 0).unwrap();
        assert_eq!(layout.get(Field::engineFf), built_for());
    }

    /// The compiler bakes engine layout (the Shape bits, the Value tags,
    /// ...) per engine version, so a snapshot from another engine's shell
    /// would be compiled with the wrong constants and no error: ff161 moved a
    /// Shape bit that ff160 has elsewhere, with the Value tags unchanged.
    #[test]
    fn a_descriptor_from_another_engine_is_refused() {
        let other = built_for() - 1;
        let image = descriptor(other);
        let err = match Layout::read(&SliceMem(&image), 0) {
            Ok(_) => panic!("a descriptor from ff{other} was read"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains(&format!("ff{other}")), "{err}");
        assert!(
            err.contains(night_compiler::opcodes::ENGINE_VERSION),
            "{err}"
        );
    }
}
