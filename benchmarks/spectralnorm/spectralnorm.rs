use std::env::args;

fn times(input: &[f64], transpose: bool) -> Vec<f64> {
    (0..input.len()).map(|i| {
        let mut sum = 0.0;
        for (j, value) in input.iter().enumerate() {
            let k = i + j;
            let row = if transpose { j } else { i };
            sum += (1.0 / (k * (k + 1) / 2 + row + 1) as f64) * value;
        }
        sum
    }).collect()
}

fn both(input: &[f64]) -> Vec<f64> {
    times(&times(input, false), true)
}

fn main() {
    let n = args().nth(1).unwrap().parse().unwrap();
    let mut u = vec![1.0; n];
    let mut v = Vec::new();
    for _ in 0..10 {
        v = both(&u);
        u = both(&v);
    }
    let mut uv = 0.0;
    let mut vv = 0.0;
    for i in 0..n {
        uv += u[i] * v[i];
        vv += v[i] * v[i];
    }
    println!("{:.9}", (uv / vv).sqrt());
}
