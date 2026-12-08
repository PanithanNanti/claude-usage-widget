//! Reads mascot.bin (tools/pack.py): named arrays of f32, u32 or f64.

use std::collections::HashMap;

pub enum Data {
    F32(Vec<f32>),
    U32(Vec<u32>),
    F64(Vec<f64>),
}

pub struct Pack(HashMap<String, Data>);

impl Pack {
    pub fn parse(b: &[u8]) -> Result<Pack, String> {
        if b.len() < 8 || &b[..4] != b"MSC1" {
            return Err("not a mascot.bin (MSC1)".into());
        }
        let rd = |o: usize, n: usize| {
            b.get(o..o + n)
                .ok_or_else(|| "mascot.bin is cut short".to_string())
        };
        let count = u32::from_le_bytes(rd(4, 4)?.try_into().unwrap()) as usize;
        let (mut o, mut map) = (8, HashMap::new());
        for _ in 0..count {
            let l = u16::from_le_bytes(rd(o, 2)?.try_into().unwrap()) as usize;
            let name = String::from_utf8_lossy(rd(o + 2, l)?).into_owned();
            o += 2 + l;
            let kind = rd(o, 1)?[0];
            let n = u32::from_le_bytes(rd(o + 1, 4)?.try_into().unwrap()) as usize;
            o += 5;
            let size = if kind == 2 { 8 } else { 4 };
            let raw = rd(o, n * size)?;
            o += n * size;
            let data = match kind {
                0 => Data::F32(
                    raw.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| f32::from_le_bytes(*c))
                        .collect(),
                ),
                1 => Data::U32(
                    raw.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| u32::from_le_bytes(*c))
                        .collect(),
                ),
                _ => Data::F64(
                    raw.as_chunks::<8>()
                        .0
                        .iter()
                        .map(|c| f64::from_le_bytes(*c))
                        .collect(),
                ),
            };
            map.insert(name, data);
        }
        Ok(Pack(map))
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn f32s(&self, name: &str) -> Result<&[f32], String> {
        match self.0.get(name) {
            Some(Data::F32(v)) => Ok(v),
            _ => Err(format!("mascot.bin has no f32 array {name}")),
        }
    }

    pub fn u32s(&self, name: &str) -> Result<&[u32], String> {
        match self.0.get(name) {
            Some(Data::U32(v)) => Ok(v),
            _ => Err(format!("mascot.bin has no u32 array {name}")),
        }
    }

    pub fn f64s(&self, name: &str) -> Result<&[f64], String> {
        match self.0.get(name) {
            Some(Data::F64(v)) => Ok(v),
            _ => Err(format!("mascot.bin has no number {name}")),
        }
    }

    pub fn f64(&self, name: &str) -> Result<f64, String> {
        self.f64s(name)?
            .first()
            .copied()
            .ok_or_else(|| format!("{name} is empty"))
    }

    pub fn v3(&self, name: &str) -> Result<crate::math::V3, String> {
        let v = self.f64s(name)?;
        if v.len() < 3 {
            return Err(format!("{name} is not a vector"));
        }
        Ok(crate::math::V3::new(v[0], v[1], v[2]))
    }

    pub fn get(&self, name: &str) -> Option<&Data> {
        self.0.get(name)
    }
}
