use std::env::args;
use std::io::{BufWriter, Result, Write, stdout};

fn emit(out: &mut impl Write, count: usize, mut next: impl FnMut() -> u8) -> Result<()> {
    let mut line = [b'\n'; 61];
    for start in (0..count).step_by(60) {
        let n = (count - start).min(60);
        for byte in &mut line[..n] {
            *byte = next();
        }
        line[n] = b'\n';
        out.write_all(&line[..=n])?;
    }
    Ok(())
}

fn random(out: &mut impl Write, count: usize, seed: &mut u32, letters: &[u8], chances: &[f64]) -> Result<()> {
    let mut total = 0.0;
    let sums: Vec<_> = chances.iter().map(|p| {
        total += p;
        total
    }).collect();
    emit(out, count, || {
        *seed = (*seed * 3877 + 29573) % 139968;
        let r = f64::from(*seed) / 139968.0;
        letters[sums.iter().position(|&p| p >= r).unwrap()]
    })
}

fn main() -> Result<()> {
    let n: usize = args().nth(1).unwrap().parse().unwrap();
    let mut out = BufWriter::new(stdout().lock());
    let mut alu = b"GGCCGGGCGCGGTGGCTCACGCCTGTAATCCCAGCACTTTGGGAGGCCGAGGCGGGCGGATCACCTGAGGTCAGGAGTTCGAGACCAGCCTGGCCAACATGGTGAAACCCCGTCTCTACTAAAAATACAAAAATTAGCCGGGCGTGGTGGCGCGCGCCTGTAATCCCAGCTACTCGGGAGGCTGAGGCAGGAGAATCGCTTGAACCCGGGAGGCGGAGGTTGCAGTGAGCCGAGATCGCGCCACTGCACTCCAGCCTGGGCGACAGAGCGAGACTCCGTCTCAAAAA".iter().cycle();
    let mut seed = 42;
    writeln!(out, ">ONE Homo sapiens alu")?;
    emit(&mut out, n * 2, || *alu.next().unwrap())?;
    writeln!(out, ">TWO IUB ambiguity codes")?;
    random(&mut out, n * 3, &mut seed, b"acgtBDHKMNRSVWY",
        &[0.27, 0.12, 0.12, 0.27, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02])?;
    writeln!(out, ">THREE Homo sapiens frequency")?;
    random(&mut out, n * 5, &mut seed, b"acgt",
        &[0.3029549426680, 0.1979883004921, 0.1975473066391, 0.3015094502008])?;
    out.flush()
}
