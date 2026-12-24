using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

static void RegexRedux(string input)
{
    string text = Regex.Replace(input, ">[^\n]*\n|\n", "");
    int size = text.Length;
    string[] patterns = ["agggtaaa|tttaccct", "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t", "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct", "aggg[acg]aaa|ttt[cgt]ccct", "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct"];
    foreach (string pattern in patterns)
        Console.WriteLine($"{pattern} {Regex.Count(text, pattern)}");
    string[] rules = ["tHa[Nt]", "aND|caN|Ha[DS]|WaS", "a[NSt]|BY", "<[^>]*>", "\\|[^|][^|]*\\|"];
    string[] replacements = ["<4>", "<3>", "<2>", "|", "-"];
    for (int i = 0; i < rules.Length; i++)
        text = Regex.Replace(text, rules[i], replacements[i]);
    Console.WriteLine($"\n{input.Length}\n{size}\n{text.Length}");
}

static void KNucleotide(string input)
{
    int start = input.IndexOf('\n', input.IndexOf(">THREE", StringComparison.Ordinal)) + 1;
    string seq = input[start..].Replace("\n", "").ToUpperInvariant();
    for (int k = 1; k <= 2; k++)
    {
        var counts = new Dictionary<string, long>();
        for (int i = 0; i + k <= seq.Length; i++)
        {
            string key = seq.Substring(i, k);
            counts[key] = counts.GetValueOrDefault(key) + 1;
        }
        foreach (string key in counts.Keys.Order(StringComparer.Ordinal))
            Console.WriteLine($"{key} {counts[key]}");
    }
    string[] queries = ["GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"];
    foreach (string query in queries)
    {
        int count = 0;
        for (int i = 0; i + query.Length <= seq.Length; i++)
            if (seq[i] == 'G' && seq.AsSpan(i, query.Length).SequenceEqual(query)) count++;
        Console.WriteLine($"{count}\t{query}");
    }
}

static void Revcomp(string input)
{
    const string letters = "ACGTUMRWSYKVHDBN";
    const string pairs = "TGCAAKYWSRMBDHVN";
    char[] table = new char[128];
    for (int i = 0; i < letters.Length; i++)
        table[letters[i]] = table[letters[i]+32] = pairs[i];
    using var output = new StreamWriter(Console.OpenStandardOutput());
    foreach (string record in input.Split('>', StringSplitOptions.RemoveEmptyEntries))
    {
        int start = record.IndexOf('\n') + 1;
        output.Write('>');
        output.Write(record.AsSpan(0, start));
        int col = 0;
        for (int i = record.Length - 1; i >= start; i--)
        {
            if (record[i] == '\n') continue;
            output.Write(table[record[i]]);
            if (++col % 60 == 0 || i == start) output.Write('\n');
        }
    }
}

static void Mandelbrot(int n)
{
    using var output = new BufferedStream(Console.OpenStandardOutput());
    output.Write(Encoding.ASCII.GetBytes($"P4\n{n} {n}\n"));
    for (int y = 0; y < n; y++)
    {
        byte bits = 0;
        for (int x = 0; x < n; x++)
        {
            double cr = 2.0*x/n - 1.5, ci = 2.0*y/n - 1, r = 0, t = 0;
            for (int j = 0; j < 50 && r*r + t*t <= 4; j++)
                (r, t) = (r*r - t*t + cr, 2*r*t + ci);
            bits = (byte)(bits * 2 + (r*r + t*t <= 4 ? 1 : 0));
            if (x % 8 == 7) output.WriteByte(bits);
        }
    }
}

static void PiDigits(int n)
{
    long[] cells = new long[(n + 10)*10/3 + 1];
    Array.Fill(cells, 2L);
    long[] digits = new long[n+10];
    for (int j = 0; j < digits.Length; j++)
    {
        long carry = 0;
        for (int i = cells.Length; i > 0; i--)
        {
            long v = 10*cells[i-1] + carry*i;
            cells[i-1] = v % (2*i-1);
            carry = v / (2*i-1);
        }
        cells[0] = carry % 10;
        digits[j] = carry / 10;
        if (digits[j] == 10)
        {
            int at = j-1;
            while (digits[at] == 9) digits[at--] = 0;
            digits[at]++;
            digits[j] = 0;
        }
    }
    for (int j = 0; j < n; j++)
    {
        Console.Write(digits[j]);
        if (j % 10 == 9) Console.WriteLine($"\t:{j+1}");
    }
}

static long Fib(int n) => n < 2 ? n : Fib(n-1) + Fib(n-2);

static long Lifetime(int n)
{
    var items = new Stack<Item>();
    long total = 0;
    for (int i = 0; i < n; i++)
    {
        for (int j = 0; j < 128; j++) items.Push(new Item((128*i+j)%97));
        while (items.Count > 0) total += items.Pop().Value;
    }
    return total;
}

static long Strings(int n)
{
    var builder = new StringBuilder();
    for (int i = 0; i < n; i++) builder.Append(i % 2 == 0 ? "abcdefgh" : "xyz");
    string data = builder.ToString();
    long total = 0;
    for (int i = 0; i < data.Length; i += 7) total += data[i];
    return total;
}

static long Words(string input)
{
    var counts = new Dictionary<string, long>();
    foreach (string word in input.Split('\n', StringSplitOptions.RemoveEmptyEntries))
        counts[word] = counts.GetValueOrDefault(word) + 1;
    long total = 0;
    foreach (long count in counts.Values) total += count * count;
    return total;
}

static long Checksum(List<long> data)
{
    long total = 0;
    for (int i = 0; i < data.Count; i++) total += data[i] * (i % 97 + 1);
    return total;
}

static List<long> Values(int n)
{
    var data = new List<long>();
    for (int i = 0; i < n; i++) data.Add(i * 7919L % 65521);
    return data;
}

static long Graph(int n)
{
    var edges = new long[n];
    var seen = new bool[n];
    for (int i = 0; i < n; i++) edges[i] = (i * 7919L + 17) % n;
    var queue = new List<long> { 0 };
    seen[0] = true;
    for (int i = 0; i < n; i++)
    {
        long v = queue[i];
        for (int j = 0; j < 2; j++)
        {
            long next = j == 0 ? (v+1)%n : edges[v];
            if (!seen[next])
            {
                seen[next] = true;
                queue.Add(next);
            }
        }
    }
    return Checksum(queue);
}

static long Matrix(int n)
{
    var data = Values(n*n);
    var output = new List<long>();
    for (int i = 0; i < n; i++)
        for (int j = 0; j < n; j++)
        {
            long sum = 0;
            for (int k = 0; k < n; k++) sum += data[i*n+k] * data[k*n+j];
            output.Add(sum % 65521);
        }
    return Checksum(output);
}

static long ParseJson(byte[] input)
{
    var reader = new Utf8JsonReader(input);
    var data = new List<long>();
    if (!reader.Read() || reader.TokenType != JsonTokenType.StartArray) throw new JsonException();
    while (reader.Read() && reader.TokenType != JsonTokenType.EndArray) data.Add(reader.GetInt64());
    return Checksum(data);
}

int n = int.Parse(args[1]);
string Read(string kind) => File.ReadAllText($"target/{kind}-{n}");
switch (args[0])
{
    case "mandelbrot": Mandelbrot(n); break;
    case "pidigits": PiDigits(n); break;
    case "knucleotide": KNucleotide(Read("dna")); break;
    case "revcomp": Revcomp(Read("dna")); break;
    case "regexredux": RegexRedux(Read("dna")); break;
    case "words": Console.WriteLine(Words(Read("words"))); break;
    case "strings": Console.WriteLine(Strings(n)); break;
    case "calls": Console.WriteLine(Fib(n)); break;
    case "lifetime": Console.WriteLine(Lifetime(n)); break;
    case "matrix": Console.WriteLine(Matrix(n)); break;
    case "graph": Console.WriteLine(Graph(n)); break;
    case "growth": Console.WriteLine(Checksum(Values(n))); break;
    case "json": Console.WriteLine(ParseJson(File.ReadAllBytes($"target/json-{n}"))); break;
    case "sorting":
        var data = Values(n);
        data.Sort();
        Console.WriteLine(Checksum(data));
        break;
    default: throw new ArgumentException();
}

sealed record Item(long Value);
