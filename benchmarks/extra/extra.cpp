#include <algorithm>
#include <array>
#include <charconv>
#include <fstream>
#include <iostream>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>
#include "patterns.h"

using namespace std;

static long fib(long n) {
    return n < 2 ? n : fib(n - 1) + fib(n - 2);
}

static void mandelbrot(long n) {
    printf("P4\n%ld %ld\n", n, n);
    for (long y = 0; y < n; y++) {
        unsigned char bits = 0;
        for (long x = 0; x < n; x++) {
            double cr = 2.0*x/n - 1.5, ci = 2.0*y/n - 1, r = 0, t = 0;
            for (int j = 0; j < 50 && r*r + t*t <= 4; j++) {
                double next = r*r - t*t + cr;
                t = 2*r*t + ci;
                r = next;
            }
            bits = bits * 2 + (r*r + t*t <= 4);
            if (x % 8 == 7) putchar(bits);
        }
    }
}

static void pidigits(long n) {
    long len = (n + 10) * 10 / 3 + 1;
    vector<long> cells(len, 2), digits(n + 10);
    for (long j = 0; j < n + 10; j++) {
        long carry = 0;
        for (long i = len; i > 0; i--) {
            long v = 10 * cells[i-1] + carry * i;
            cells[i-1] = v % (2*i - 1);
            carry = v / (2*i - 1);
        }
        cells[0] = carry % 10;
        digits[j] = carry / 10;
        if (digits[j] == 10) {
            long at = j - 1;
            while (digits[at] == 9) digits[at--] = 0;
            digits[at]++;
            digits[j] = 0;
        }
    }
    for (long j = 0; j < n; j++) {
        putchar('0' + digits[j]);
        if (j % 10 == 9) printf("\t:%ld\n", j + 1);
    }
}

static constexpr array patterns = {"agggtaaa|tttaccct", "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t", "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct", "aggg[acg]aaa|ttt[cgt]ccct", "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct"};
static constexpr array rules = {"tHa[Nt]", "aND|caN|Ha[DS]|WaS", "a[NSt]|BY", "<[^>]*>", "\\|[^|][^|]*\\|"};
static constexpr array replacements = {"<4>", "<3>", "<2>", "|", "-"};
static constexpr array queries = {"GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"};
static const char *letters = "ACGTUMRWSYKVHDBN";
static const char *pairs = "TGCAAKYWSRMBDHVN";

static string read_input(string kind, long n) {
    ifstream stream("target/" + kind + "-" + to_string(n), ios::binary | ios::ate);
    stream.exceptions(ios::failbit | ios::badbit);
    string text(stream.tellg(), '\0');
    stream.seekg(0);
    stream.read(text.data(), text.size());
    return text;
}

static void regexredux(const string& input) {
    unique_ptr<char, decltype(&free)> text(substitute_all(">[^\n]*\n|\n", "", input.c_str()), free);
    auto size = strlen(text.get());
    for (auto pattern : patterns)
        cout << pattern << ' ' << count_matches(pattern, text.get()) << '\n';
    for (size_t i = 0; i < rules.size(); i++)
        text.reset(substitute_all(rules[i], replacements[i], text.get()));
    cout << '\n' << input.size() << '\n' << size << '\n' << strlen(text.get()) << '\n';
}

static void revcomp(const string& input) {
    array<char, 128> table{};
    for (int i = 0; letters[i]; i++)
        table[letters[i]] = table[tolower(letters[i])] = pairs[i];
    size_t pos = 0;
    while (pos < input.size()) {
        auto start = input.find('\n', pos) + 1;
        cout << input.substr(pos, start - pos);
        string seq;
        pos = start;
        while (pos < input.size() && input[pos] != '>') {
            if (input[pos] != '\n') seq += table[input[pos]];
            pos++;
        }
        reverse(seq.begin(), seq.end());
        for (size_t i = 0; i < seq.size(); i += 60)
            cout << string_view(seq).substr(i, 60) << '\n';
    }
}

static void knucleotide(const string& input) {
    string seq;
    for (auto i = input.find('\n', input.find(">THREE")) + 1; i < input.size(); i++)
        if (input[i] != '\n') seq += toupper(input[i]);
    for (size_t k : {1, 2}) {
        unordered_map<string, long> counts;
        for (size_t i = 0; i + k <= seq.size(); i++) counts[seq.substr(i,k)]++;
        vector<pair<string,long>> rows(counts.begin(), counts.end());
        sort(rows.begin(), rows.end());
        for (auto& [key, count] : rows) cout << key << ' ' << count << '\n';
    }
    for (string_view query : queries) {
        long count = 0;
        for (size_t i = 0; i + query.size() <= seq.size(); i++)
            if (seq[i] == 'G' && string_view(seq).substr(i,query.size()) == query) count++;
        cout << count << '\t' << query << '\n';
    }
}

static long words(const string& input) {
    unordered_map<string, long> counts;
    size_t start = 0;
    while (start < input.size()) {
        auto end = input.find('\n', start);
        counts[input.substr(start, end - start)]++;
        start = end + 1;
    }
    long total = 0;
    for (auto& [key, count] : counts) total += count * count;
    return total;
}

static long strings(long n) {
    string text;
    for (long i = 0; i < n; i++) text += i % 2 ? "xyz" : "abcdefgh";
    long total = 0;
    for (size_t i = 0; i < text.size(); i += 7) total += text[i];
    return total;
}

static long lifetime(long n) {
    vector<unique_ptr<long>> items;
    long total = 0;
    for (long i = 0; i < n; i++) {
        for (long j = 0; j < 128; j++) items.push_back(make_unique<long>((128*i + j) % 97));
        while (!items.empty()) {
            total += *items.back();
            items.pop_back();
        }
    }
    return total;
}

static long checksum(const vector<long>& data) {
    long total = 0;
    for (size_t i = 0; i < data.size(); i++) total += data[i] * (i % 97 + 1);
    return total;
}

static vector<long> values(long n) {
    vector<long> data;
    for (long i = 0; i < n; i++) data.push_back(i * 7919 % 65521);
    return data;
}

static long graph(long n) {
    vector<long> edges, queue{0};
    vector<char> seen(n);
    for (long i = 0; i < n; i++) edges.push_back((i * 7919 + 17) % n);
    seen[0] = 1;
    for (size_t i = 0; i < queue.size(); i++) {
        auto v = queue[i];
        for (auto next : {(v + 1) % n, edges[v]}) {
            if (!seen[next]) {
                seen[next] = 1;
                queue.push_back(next);
            }
        }
    }
    return checksum(queue);
}

static long matrix(long n) {
    auto data = values(n*n);
    vector<long> out;
    for (long i = 0; i < n; i++)
        for (long j = 0; j < n; j++) {
            long sum = 0;
            for (long k = 0; k < n; k++) sum += data[i*n+k] * data[k*n+j];
            out.push_back(sum % 65521);
        }
    return checksum(out);
}

static long parse_json(string_view text) {
    vector<long> data;
    if (text.front() != '[' || text.back() != ']') abort();
    auto pos = text.data() + 1, end = text.data() + text.size() - 1;
    while (pos < end) {
        long number;
        auto [next, ec] = from_chars(pos, end, number);
        if (ec != errc{} || (*next != ',' && next != end)) abort();
        data.push_back(number);
        pos = next + 1;
    }
    return checksum(data);
}

int main(int argc, char **argv) {
    ios::sync_with_stdio(false);
    string name = argv[1];
    long n = stol(argv[2]);
    if (name == "mandelbrot") mandelbrot(n);
    else if (name == "pidigits") pidigits(n);
    else if (name == "calls") cout << fib(n);
    else if (name == "strings") cout << strings(n);
    else if (name == "lifetime") cout << lifetime(n);
    else if (name == "matrix") cout << matrix(n);
    else if (name == "graph") cout << graph(n);
    else if (name == "growth") cout << checksum(values(n));
    else if (name == "sorting") {
        auto data = values(n);
        sort(data.begin(), data.end());
        cout << checksum(data);
    } else if (name == "words") cout << words(read_input(name, n));
    else if (name == "json") cout << parse_json(read_input(name, n));
    else if (name == "knucleotide") knucleotide(read_input("dna", n));
    else if (name == "regexredux") regexredux(read_input("dna", n));
    else if (name == "revcomp") revcomp(read_input("dna", n));
    else return 1;
    if (name != "mandelbrot" && name != "pidigits" && name != "knucleotide"
        && name != "regexredux" && name != "revcomp") cout << '\n';
}
