//! A teaching run in parts (`--state DIR --steps N`), each part a process of its own: taught in full, the GPU's memory
//! grew with every step until it ran out between steps 150 and 450, whatever was tried against it in the process, and a
//! process started anew starts from the memory a first step takes. So a part saves what the next goes on from: every
//! variable taught, the optimiser's moments and steps, and where in the lessons it got to; the lessons themselves are
//! kept once (`--examples FILE`), which takes a part a minute or two to start rather than the 25 that making them takes.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use candle_core::{Device, Tensor, Var};

use crate::train::{Adam, Ex};

const MAGIC: &[u8; 8] = b"CLDXEXS1";

/// The lessons as tokens, for the runs after the first: made from `seed` and `each`, which a run that reads them back
/// must ask for too.
pub fn save_examples(path: &Path, exs: &[Ex], seed: u64, each: usize) -> Result<()> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&seed.to_le_bytes());
    out.extend_from_slice(&(each as u64).to_le_bytes());
    out.extend_from_slice(&(exs.len() as u64).to_le_bytes());
    for e in exs {
        ensure!(e.mask.len() == e.suffix.len(), "a lesson with {} tokens and {} weights", e.suffix.len(), e.mask.len());
        out.extend_from_slice(&(e.suffix.len() as u32).to_le_bytes());
        e.suffix.iter().for_each(|t| out.extend_from_slice(&t.to_le_bytes()));
        e.mask.iter().for_each(|m| out.extend_from_slice(&m.to_le_bytes()));
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &out).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

/// the lessons `save_examples` kept, refused when they were made from another seed or number a kind
pub fn load_examples(path: &Path, seed: u64, each: usize) -> Result<Vec<Ex>> {
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut raw))
        .with_context(|| format!("reading {}", path.display()))?;
    let mut at = 0;
    ensure!(take(&raw, &mut at, 8, path)? == MAGIC, "{} holds no lessons", path.display());
    let word = |b: &[u8]| u64::from_le_bytes(b.try_into().expect("eight bytes"));
    let (s, e) = (word(take(&raw, &mut at, 8, path)?), word(take(&raw, &mut at, 8, path)?));
    if s != seed || e != each as u64 {
        bail!("{} holds the lessons of --seed {s} --each {e}, not --seed {seed} --each {each}", path.display());
    }
    let n = word(take(&raw, &mut at, 8, path)?) as usize;
    let mut exs = Vec::with_capacity(n);
    for _ in 0..n {
        let len = u32::from_le_bytes(take(&raw, &mut at, 4, path)?.try_into().expect("four bytes")) as usize;
        let suffix = take(&raw, &mut at, len * 4, path)?
            .chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().expect("four")))
            .collect();
        let mask = take(&raw, &mut at, len * 4, path)?
            .chunks(4)
            .map(|c| f32::from_le_bytes(c.try_into().expect("four")))
            .collect();
        exs.push(Ex { suffix, mask });
    }
    Ok(exs)
}

/// the next `n` bytes of `raw` from `at`, which moves past them
fn take<'a>(raw: &'a [u8], at: &mut usize, n: usize, path: &Path) -> Result<&'a [u8]> {
    ensure!(*at + n <= raw.len(), "{} ends early", path.display());
    *at += n;
    Ok(&raw[*at - n..*at])
}

/// where a run got to: the steps taken, and the epoch and batch to go on from (a batch past an epoch's last is its end,
/// where the epoch's outputs are written)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub step: usize,
    pub epoch: usize,
    pub batch: usize,
}

/// what a run saved: where it got to, its variables, and its optimiser's steps and moments
pub struct Saved {
    pub place: Place,
    pub vars: Vec<Tensor>,
    pub adam_t: i32,
    pub m: Vec<Tensor>,
    pub v: Vec<Tensor>,
}

/// Saves the run's state into `dir`: the variables and the optimiser's moments as one safetensors file, and where it
/// got to as JSON, each written whole before it replaces the one before.
pub fn save(dir: &Path, vars: &[Var], opt: &Adam, place: Place) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    let (t, m, v) = opt.state();
    let mut tensors: HashMap<String, Tensor> = HashMap::new();
    for (i, var) in vars.iter().enumerate() {
        tensors.insert(format!("var.{i}"), var.as_tensor().detach());
        tensors.insert(format!("m.{i}"), m[i].clone());
        tensors.insert(format!("v.{i}"), v[i].clone());
    }
    let tmp = dir.join("state.part");
    candle_core::safetensors::save(&tensors, &tmp)?;
    std::fs::rename(&tmp, dir.join("state.safetensors"))?;
    let json = serde_json::json!({
        "step": place.step, "epoch": place.epoch, "batch": place.batch, "adam_t": t, "vars": vars.len()
    });
    let tmp = dir.join("place.part");
    std::fs::File::create(&tmp)?.write_all(json.to_string().as_bytes())?;
    std::fs::rename(&tmp, dir.join("place.json"))?;
    Ok(())
}

/// the state `save` left in `dir`, if it left one
pub fn load(dir: &Path, dev: &Device) -> Result<Option<Saved>> {
    let (st, pl) = (dir.join("state.safetensors"), dir.join("place.json"));
    if !st.exists() || !pl.exists() {
        return Ok(None);
    }
    let place: serde_json::Value = serde_json::from_slice(&std::fs::read(&pl)?)?;
    let num = |k: &str| place[k].as_u64().with_context(|| format!("{} has no {k}", pl.display()));
    let n = num("vars")? as usize;
    let mut tensors = candle_core::safetensors::load(&st, dev)?;
    let mut take = |k: String| tensors.remove(&k).with_context(|| format!("{} has no {k}", st.display()));
    let (mut vars, mut m, mut v) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        vars.push(take(format!("var.{i}"))?);
        m.push(take(format!("m.{i}"))?);
        v.push(take(format!("v.{i}"))?);
    }
    Ok(Some(Saved {
        place: Place { step: num("step")? as usize, epoch: num("epoch")? as usize, batch: num("batch")? as usize },
        vars,
        adam_t: num("adam_t")? as i32,
        m,
        v,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lessons_kept_read_back_as_they_were_made_and_not_for_another_seed() {
        let dir = std::env::temp_dir().join(format!("ludwie-tune-exs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("examples.bin");
        let exs =
            vec![Ex { suffix: vec![1, 2, 3], mask: vec![0.0, 1.0, 0.5] }, Ex { suffix: vec![9], mask: vec![1.0] }];
        save_examples(&path, &exs, 10, 16).unwrap();
        let back = load_examples(&path, 10, 16).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].suffix.clone(), back[0].mask.clone()), (vec![1, 2, 3], vec![0.0, 1.0, 0.5]));
        assert_eq!((back[1].suffix.clone(), back[1].mask.clone()), (vec![9], vec![1.0]));
        assert!(load_examples(&path, 11, 16).is_err(), "another seed");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_run_saved_goes_on_from_its_variables_its_moments_and_its_place() {
        let dir = std::env::temp_dir().join(format!("ludwie-tune-state-{}", std::process::id()));
        let dev = Device::Cpu;
        let vars = vec![
            Var::from_tensor(&Tensor::new(&[1f32, 2.0, 3.0], &dev).unwrap()).unwrap(),
            Var::from_tensor(&Tensor::new(&[[4f32, 5.0], [6.0, 7.0]], &dev).unwrap()).unwrap(),
        ];
        let mut opt = Adam::new(&vars, 0.0).unwrap();
        let grads = vec![
            Tensor::new(&[0.5f32, -0.5, 1.0], &dev).unwrap(),
            Tensor::new(&[[1f32, 1.0], [1.0, 1.0]], &dev).unwrap(),
        ];
        opt.step(&vars, &grads, 0.1).unwrap();
        let place = Place { step: 1, epoch: 1, batch: 1 };
        save(&dir, &vars, &opt, place).unwrap();
        let saved = load(&dir, &dev).unwrap().expect("a state");
        assert_eq!(saved.place, place);
        assert_eq!(saved.adam_t, 1);
        for (a, b) in vars.iter().zip(&saved.vars) {
            assert_eq!(
                a.as_tensor().flatten_all().unwrap().to_vec1::<f32>().unwrap(),
                b.flatten_all().unwrap().to_vec1::<f32>().unwrap()
            );
        }
        let (_, m, _) = opt.state();
        assert_eq!(m[0].to_vec1::<f32>().unwrap(), saved.m[0].to_vec1::<f32>().unwrap());
        assert!(load(&dir.join("none"), &dev).unwrap().is_none(), "no state");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
