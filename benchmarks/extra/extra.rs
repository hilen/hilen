use std::collections::HashMap;
use std::env::args;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fs::read_to_string;
use std::io::{stdout, Write};

unsafe extern "C" {
    fn count_matches(pattern: *const c_char, text: *const c_char) -> i32;
    fn substitute_all(pattern: *const c_char, replacement: *const c_char, text: *const c_char) -> *mut c_char;
    fn free(ptr: *mut c_void);
}

fn replace(pattern: &str, replacement: &str, text: &CStr) -> CString {
    let pattern = CString::new(pattern).unwrap();
    let replacement = CString::new(replacement).unwrap();
    unsafe {
        let result = substitute_all(pattern.as_ptr(), replacement.as_ptr(), text.as_ptr());
        let copy = CStr::from_ptr(result).to_owned();
        free(result.cast());
        copy
    }
}

fn regexredux(input: String) {
    let length = input.len();
    let mut text = replace(">[^\n]*\n|\n", "", &CString::new(input).unwrap());
    let size = text.as_bytes().len();
    for pattern in ["agggtaaa|tttaccct", "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t", "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct", "aggg[acg]aaa|ttt[cgt]ccct", "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct"] {
        let re = CString::new(pattern).unwrap();
        let count = unsafe { count_matches(re.as_ptr(), text.as_ptr()) };
        println!("{pattern} {count}");
    }
    let rules = ["tHa[Nt]", "aND|caN|Ha[DS]|WaS", "a[NSt]|BY", "<[^>]*>", "\\|[^|][^|]*\\|"];
    for (pattern, replacement) in rules.iter().zip(["<4>", "<3>", "<2>", "|", "-"]) {
        text = replace(pattern, replacement, &text);
    }
    println!("\n{length}\n{size}\n{}", text.as_bytes().len());
}

fn knucleotide(input: &str) {
    let (_, record) = input.split_once(">THREE").unwrap();
    let seq = record.lines().skip(1).collect::<String>().to_ascii_uppercase();
    for k in 1..=2 {
        let mut counts = HashMap::new();
        for i in 0..=seq.len()-k {
            *counts.entry(&seq[i..i+k]).or_insert(0_u64) += 1;
        }
        let mut rows: Vec<_> = counts.into_iter().collect();
        rows.sort_unstable();
        for (key, count) in rows {
            println!("{key} {count}");
        }
    }
    for query in ["GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"] {
        let count = seq.as_bytes().windows(query.len())
            .filter(|s| s[0] == b'G' && *s == query.as_bytes()).count();
        println!("{count}\t{query}");
    }
}

fn revcomp(input: &str) {
    let mut table = [0; 128];
    for (x, y) in b"ACGTUMRWSYKVHDBN".iter().zip(b"TGCAAKYWSRMBDHVN") {
        table[*x as usize] = *y;
        table[x.to_ascii_lowercase() as usize] = *y;
    }
    let mut out = stdout().lock();
    for record in input.split('>').skip(1) {
        let (header, data) = record.split_once('\n').unwrap();
        writeln!(out, ">{header}").unwrap();
        let seq: Vec<u8> = data.bytes().rev().filter(|&x| x != b'\n')
            .map(|x| table[x as usize]).collect();
        for line in seq.chunks(60) {
            out.write_all(line).unwrap();
            out.write_all(b"\n").unwrap();
        }
    }
}

fn mandelbrot(n: usize) {
    let mut out = stdout().lock();
    writeln!(out, "P4\n{n} {n}").unwrap();
    let mut line = Vec::new();
    for y in 0..n {
        line.clear();
        let mut bits = 0_u8;
        for x in 0..n {
            let cr = 2.0 * x as f64 / n as f64 - 1.5;
            let ci = 2.0 * y as f64 / n as f64 - 1.0;
            let (mut r, mut t) = (0.0, 0.0);
            for _ in 0..50 {
                if r*r + t*t > 4.0 {
                    break;
                }
                (r, t) = (r*r - t*t + cr, 2.0*r*t + ci);
            }
            bits = bits << 1 | u8::from(r*r + t*t <= 4.0);
            if x % 8 == 7 {
                line.push(bits);
            }
        }
        out.write_all(&line).unwrap();
    }
}

fn pidigits(n: usize) {
    let len = (n+10)*10/3+1;
    let mut cells = vec![2; len];
    let mut digits = vec![0; n+10];
    for j in 0..n+10 {
        let mut carry = 0;
        for i in (1..=len).rev() {
            let v = 10*cells[i-1] + carry*i;
            cells[i-1] = v % (2*i-1);
            carry = v / (2*i-1);
        }
        cells[0] = carry % 10;
        digits[j] = carry / 10;
        if digits[j] == 10 {
            let mut at = j-1;
            while digits[at] == 9 {
                digits[at] = 0;
                at -= 1;
            }
            digits[at] += 1;
            digits[j] = 0;
        }
    }
    for (j, digit) in digits[..n].iter().enumerate() {
        print!("{digit}");
        if j % 10 == 9 {
            println!("\t:{}", j+1);
        }
    }
}

fn fib(n: usize) -> usize {
    if n < 2 { n } else { fib(n-1) + fib(n-2) }
}

fn lifetime(n: usize) -> usize {
    let mut items = Vec::new();
    let mut total = 0;
    for i in 0..n {
        for j in 0..128 {
            items.push(Box::new((128*i + j) % 97));
        }
        while let Some(item) = items.pop() {
            total += *item;
        }
    }
    total
}

fn strings(n: usize) -> usize {
    let mut text = String::new();
    for i in 0..n {
        text.push_str(if i % 2 == 0 { "abcdefgh" } else { "xyz" });
    }
    text.bytes().step_by(7).map(usize::from).sum()
}

fn words(input: &str) -> usize {
    let mut counts = HashMap::new();
    for key in input.split_ascii_whitespace() {
        *counts.entry(key).or_insert(0_usize) += 1;
    }
    counts.values().map(|count| count * count).sum()
}

fn checksum(data: &[usize]) -> usize {
    data.iter().enumerate().map(|(i, v)| v * (i % 97 + 1)).sum()
}

fn values(n: usize) -> Vec<usize> {
    let mut data = Vec::new();
    for i in 0..n {
        data.push(i * 7919 % 65521);
    }
    data
}

fn graph(n: usize) -> usize {
    let mut edges = Vec::new();
    for i in 0..n {
        edges.push((i*7919 + 17) % n);
    }
    let mut queue = vec![0];
    let mut seen = vec![false; n];
    seen[0] = true;
    for i in 0..n {
        let v = queue[i];
        for next in [(v+1)%n, edges[v]] {
            if !seen[next] {
                seen[next] = true;
                queue.push(next);
            }
        }
    }
    checksum(&queue)
}

fn matrix(n: usize) -> usize {
    let data = values(n*n);
    let mut out = Vec::new();
    for i in 0..n {
        for j in 0..n {
            let mut sum = 0;
            for k in 0..n {
                sum += data[i*n+k] * data[k*n+j];
            }
            out.push(sum % 65521);
        }
    }
    checksum(&out)
}

fn parse_json(text: &str) -> usize {
    let body = text.strip_prefix('[').unwrap().strip_suffix(']').unwrap();
    let data: Vec<usize> = body.split(',').map(|s| s.parse().unwrap()).collect();
    checksum(&data)
}

fn main() {
    let name = args().nth(1).unwrap();
    let n: usize = args().nth(2).unwrap().parse().unwrap();
    let input = |kind| read_to_string(format!("target/{kind}-{n}")).unwrap();
    let total = match name.as_str() {
        "knucleotide" => return knucleotide(&input("dna")),
        "revcomp" => return revcomp(&input("dna")),
        "regexredux" => return regexredux(input("dna")),
        "pidigits" => return pidigits(n),
        "mandelbrot" => return mandelbrot(n),
        "growth" => checksum(&values(n)),
        "sorting" => {
            let mut data = values(n);
            data.sort_unstable();
            checksum(&data)
        }
        "words" => words(&input("words")),
        "strings" => strings(n),
        "calls" => fib(n),
        "lifetime" => lifetime(n),
        "json" => parse_json(&input("json")),
        "graph" => graph(n),
        "matrix" => matrix(n),
        _ => panic!("unknown test"),
    };
    println!("{total}");
}
