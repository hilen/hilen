static double[] Times(double[] input, bool transpose)
{
    var output = new double[input.Length];
    for (int i = 0; i < input.Length; i++)
    {
        double sum = 0;
        for (int j = 0; j < input.Length; j++)
        {
            int k = i + j;
            int row = transpose ? j : i;
            sum += 1.0 / (k * (k + 1) / 2 + row + 1) * input[j];
        }
        output[i] = sum;
    }
    return output;
}

static double[] Both(double[] input) => Times(Times(input, false), true);

int n = int.Parse(args[0]);
var u = new double[n];
Array.Fill(u, 1.0);
double[] v = [];
for (int i = 0; i < 10; i++)
{
    v = Both(u);
    u = Both(v);
}
double uv = 0, vv = 0;
for (int i = 0; i < n; i++)
{
    uv += u[i] * v[i];
    vv += v[i] * v[i];
}
Console.WriteLine($"{Math.Sqrt(uv / vv):F9}");
