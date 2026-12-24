use std::env::args;
use std::f64::consts::PI;

const SOLAR: f64 = 4.0 * PI * PI;

struct Body {
    x: f64, y: f64, z: f64,
    vx: f64, vy: f64, vz: f64,
    mass: f64,
}

fn planet([x, y, z, vx, vy, vz, mass]: [f64; 7]) -> Body {
    Body { x, y, z, vx: vx * 365.24, vy: vy * 365.24, vz: vz * 365.24, mass: mass * SOLAR }
}

fn energy(bodies: &[Body]) -> f64 {
    let mut total = 0.0;
    for (i, a) in bodies.iter().enumerate() {
        total += 0.5 * a.mass * (a.vx*a.vx + a.vy*a.vy + a.vz*a.vz);
        for b in &bodies[i + 1..] {
            let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
            total -= a.mass * b.mass / (x*x + y*y + z*z).sqrt();
        }
    }
    total
}

fn advance(bodies: &mut [Body]) {
    for i in 0..bodies.len() {
        let (first, rest) = bodies.split_at_mut(i + 1);
        let a = &mut first[i];
        for b in rest {
            let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
            let d = x*x + y*y + z*z;
            let mag = 0.01 / (d * d.sqrt());
            a.vx -= x * b.mass * mag;
            a.vy -= y * b.mass * mag;
            a.vz -= z * b.mass * mag;
            b.vx += x * a.mass * mag;
            b.vy += y * a.mass * mag;
            b.vz += z * a.mass * mag;
        }
    }
    for a in bodies {
        a.x += 0.01 * a.vx;
        a.y += 0.01 * a.vy;
        a.z += 0.01 * a.vz;
    }
}

fn main() {
    let n: usize = args().nth(1).unwrap().parse().unwrap();
    let mut bodies = [
        planet([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
        planet([4.84143144246472090e+00, -1.16032004402742839e+00, -1.03622044471123109e-01, 1.66007664274403694e-03, 7.69901118419740425e-03, -6.90460016972063023e-05, 9.54791938424326609e-04]),
        planet([8.34336671824457987e+00, 4.12479856412430479e+00, -4.03523417114321381e-01, -2.76742510726862411e-03, 4.99852801234917238e-03, 2.30417297573763929e-05, 2.85885980666130812e-04]),
        planet([1.28943695621391310e+01, -1.51111514016986312e+01, -2.23307578892655734e-01, 2.96460137564761618e-03, 2.37847173959480950e-03, -2.96589568540237556e-05, 4.36624404335156298e-05]),
        planet([1.53796971148509165e+01, -2.59193146099879641e+01, 1.79258772950371181e-01, 2.68067772490389322e-03, 1.62824170038242295e-03, -9.51592254519715870e-05, 5.15138902046611451e-05]),
    ];
    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
    for a in &bodies {
        x += a.vx * a.mass;
        y += a.vy * a.mass;
        z += a.vz * a.mass;
    }
    bodies[0].vx = -x / SOLAR;
    bodies[0].vy = -y / SOLAR;
    bodies[0].vz = -z / SOLAR;
    println!("{:.9}", energy(&bodies));
    for _ in 0..n {
        advance(&mut bodies);
    }
    println!("{:.9}", energy(&bodies));
}
