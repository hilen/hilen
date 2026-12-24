int n = int.Parse(args[0]);
int seed = 42;
using var output = new StreamWriter(Console.OpenStandardOutput());
const string alu = "GGCCGGGCGCGGTGGCTCACGCCTGTAATCCCAGCACTTTGGGAGGCCGAGGCGGGCGGATCACCTGAGGTCAGGAGTTCGAGACCAGCCTGGCCAACATGGTGAAACCCCGTCTCTACTAAAAATACAAAAATTAGCCGGGCGTGGTGGCGCGCGCCTGTAATCCCAGCTACTCGGGAGGCTGAGGCAGGAGAATCGCTTGAACCCGGGAGGCGGAGGTTGCAGTGAGCCGAGATCGCGCCACTGCACTCCAGCCTGGGCGACAGAGCGAGACTCCGTCTCAAAAA";
output.WriteLine(">ONE Homo sapiens alu");
for (int i = 0; i < 2 * n; i++)
{
    output.Write(alu[i % alu.Length]);
    if (i % 60 == 59 || i + 1 == 2 * n)
        output.WriteLine();
}
output.WriteLine(">TWO IUB ambiguity codes");
RandomFasta(n * 3, "acgtBDHKMNRSVWY",
    [0.27, 0.12, 0.12, 0.27, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02]);
output.WriteLine(">THREE Homo sapiens frequency");
RandomFasta(n * 5, "acgt", [0.3029549426680, 0.1979883004921, 0.1975473066391, 0.3015094502008]);

void RandomFasta(int count, string letters, double[] sums)
{
    for (int i = 1; i < sums.Length; i++)
        sums[i] += sums[i - 1];
    for (int i = 0; i < count; i++)
    {
        seed = (seed * 3877 + 29573) % 139968;
        double r = seed / 139968.0;
        int k = 0;
        while (sums[k] < r)
            k++;
        output.Write(letters[k]);
        if (i % 60 == 59 || i + 1 == count)
            output.WriteLine();
    }
}
