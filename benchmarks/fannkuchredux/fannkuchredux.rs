use std::env::args;

fn main() {
    let n = args().nth(1).unwrap().parse().unwrap();
    let mut order: Vec<usize> = (0..n).collect();
    let mut perm = vec![0; n];
    let mut count = vec![0; n];
    let (mut checksum, mut maximum, mut sign) = (0, 0, 1);
    let mut r = n;
    loop {
        while r > 1 {
            count[r - 1] = r;
            r -= 1;
        }
        perm.copy_from_slice(&order);
        let mut flips = 0;
        while perm[0] != 0 {
            let k = perm[0];
            perm[..=k].reverse();
            flips += 1;
        }
        maximum = maximum.max(flips);
        checksum += sign * flips;
        sign = -sign;
        loop {
            if r == n {
                println!("{checksum}\nPfannkuchen({n}) = {maximum}");
                return;
            }
            order[..=r].rotate_left(1);
            count[r] -= 1;
            if count[r] > 0 {
                break;
            }
            r += 1;
        }
    }
}
