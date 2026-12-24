Body[] bodies = [
    new(0, 0, 0, 0, 0, 0, 1),
    new(4.84143144246472090e+00, -1.16032004402742839e+00, -1.03622044471123109e-01, 1.66007664274403694e-03, 7.69901118419740425e-03, -6.90460016972063023e-05, 9.54791938424326609e-04),
    new(8.34336671824457987e+00, 4.12479856412430479e+00, -4.03523417114321381e-01, -2.76742510726862411e-03, 4.99852801234917238e-03, 2.30417297573763929e-05, 2.85885980666130812e-04),
    new(1.28943695621391310e+01, -1.51111514016986312e+01, -2.23307578892655734e-01, 2.96460137564761618e-03, 2.37847173959480950e-03, -2.96589568540237556e-05, 4.36624404335156298e-05),
    new(1.53796971148509165e+01, -2.59193146099879641e+01, 1.79258772950371181e-01, 2.68067772490389322e-03, 1.62824170038242295e-03, -9.51592254519715870e-05, 5.15138902046611451e-05),
];
double px = 0, py = 0, pz = 0;
foreach (var a in bodies)
{
    px += a.Vx * a.Mass;
    py += a.Vy * a.Mass;
    pz += a.Vz * a.Mass;
}
bodies[0].Vx = -px / Body.Solar;
bodies[0].Vy = -py / Body.Solar;
bodies[0].Vz = -pz / Body.Solar;
int n = int.Parse(args[0]);
Console.WriteLine($"{Energy(bodies):F9}");
for (int i = 0; i < n; i++)
    Advance(bodies);
Console.WriteLine($"{Energy(bodies):F9}");

static double Energy(Body[] bodies)
{
    double total = 0;
    for (int i = 0; i < bodies.Length; i++)
    {
        var a = bodies[i];
        total += 0.5 * a.Mass * (a.Vx*a.Vx + a.Vy*a.Vy + a.Vz*a.Vz);
        for (int j = i + 1; j < bodies.Length; j++)
        {
            var b = bodies[j];
            double x = a.X - b.X, y = a.Y - b.Y, z = a.Z - b.Z;
            total -= a.Mass * b.Mass / Math.Sqrt(x*x + y*y + z*z);
        }
    }
    return total;
}

static void Advance(Body[] bodies)
{
    for (int i = 0; i < bodies.Length; i++)
    {
        ref var a = ref bodies[i];
        for (int j = i + 1; j < bodies.Length; j++)
        {
            ref var b = ref bodies[j];
            double x = a.X - b.X, y = a.Y - b.Y, z = a.Z - b.Z;
            double d = x*x + y*y + z*z;
            double mag = 0.01 / (d * Math.Sqrt(d));
            a.Vx -= x * b.Mass * mag;
            a.Vy -= y * b.Mass * mag;
            a.Vz -= z * b.Mass * mag;
            b.Vx += x * a.Mass * mag;
            b.Vy += y * a.Mass * mag;
            b.Vz += z * a.Mass * mag;
        }
    }
    foreach (ref var a in bodies.AsSpan())
    {
        a.X += 0.01 * a.Vx;
        a.Y += 0.01 * a.Vy;
        a.Z += 0.01 * a.Vz;
    }
}

struct Body(double x, double y, double z, double vx, double vy, double vz, double mass)
{
    public const double Solar = 4 * Math.PI * Math.PI;
    public double X = x, Y = y, Z = z;
    public double Vx = vx * 365.24, Vy = vy * 365.24, Vz = vz * 365.24;
    public double Mass = mass * Solar;
}
