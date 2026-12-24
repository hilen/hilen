package main

import (
    "bufio"
    "encoding/json"
    "fmt"
    "os"
    "regexp"
    "slices"
    "strconv"
    "strings"
)

func regexredux(input string) {
    text := regexp.MustCompile(">[^\n]*\n|\n").ReplaceAllString(input, "")
    size := len(text)
    for _, pattern := range []string{"agggtaaa|tttaccct", "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t", "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct", "aggg[acg]aaa|ttt[cgt]ccct", "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct"} {
        re := regexp.MustCompile(pattern)
        count := 0
        for tail := text; ; {
            match := re.FindStringIndex(tail)
            if match == nil {
                break
            }
            count++
            tail = tail[match[1]:]
        }
        fmt.Println(pattern, count)
    }
    rules := []string{"tHa[Nt]", "aND|caN|Ha[DS]|WaS", "a[NSt]|BY", "<[^>]*>", "\\|[^|][^|]*\\|"}
    replacements := []string{"<4>", "<3>", "<2>", "|", "-"}
    for i, pattern := range rules {
        text = regexp.MustCompile(pattern).ReplaceAllString(text, replacements[i])
    }
    fmt.Printf("\n%d\n%d\n%d\n", len(input), size, len(text))
}

func knucleotide(input string) {
    _, record, _ := strings.Cut(input, ">THREE")
    _, data, _ := strings.Cut(record, "\n")
    seq := strings.ToUpper(strings.ReplaceAll(data, "\n", ""))
    for k := 1; k <= 2; k++ {
        counts := map[string]int{}
        for i := 0; i+k <= len(seq); i++ {
            counts[seq[i:i+k]]++
        }
        var keys []string
        for key := range counts {
            keys = append(keys, key)
        }
        slices.Sort(keys)
        for _, key := range keys {
            fmt.Println(key, counts[key])
        }
    }
    for _, query := range []string{"GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"} {
        count := 0
        for i := 0; i+len(query) <= len(seq); i++ {
            if seq[i] == 'G' && seq[i:i+len(query)] == query {
                count++
            }
        }
        fmt.Printf("%d\t%s\n", count, query)
    }
}

func revcomp(input string) {
    out := bufio.NewWriter(os.Stdout)
    defer out.Flush()
    var table [128]byte
    for i, x := range "ACGTUMRWSYKVHDBN" {
        table[x] = "TGCAAKYWSRMBDHVN"[i]
        table[x+32] = table[x]
    }
    for _, record := range strings.Split(input, ">")[1:] {
        header, data, _ := strings.Cut(record, "\n")
        fmt.Fprintln(out, ">"+header)
        col := 0
        for i := len(data)-1; i >= 0; i-- {
            if data[i] == '\n' {
                continue
            }
            out.WriteByte(table[data[i]])
            col++
            if col%60 == 0 || i == 0 {
                out.WriteByte('\n')
            }
        }
    }
}

func mandelbrot(n int) {
    out := bufio.NewWriter(os.Stdout)
    defer out.Flush()
    fmt.Fprintf(out, "P4\n%d %d\n", n, n)
    for y := range n {
        var bits byte
        for x := range n {
            cr := 2*float64(x)/float64(n)-1.5
            ci := 2*float64(y)/float64(n)-1
            r, t := 0.0, 0.0
            for j := 0; j < 50 && float64(r*r)+float64(t*t) <= 4; j++ {
                r, t = float64(float64(r*r)-float64(t*t))+cr, float64(2*r*t)+ci
            }
            bits <<= 1
            if float64(r*r)+float64(t*t) <= 4 {
                bits++
            }
            if x%8 == 7 {
                out.WriteByte(bits)
            }
        }
    }
}

func pidigits(n int) {
    cells := make([]int, (n+10)*10/3+1)
    digits := make([]int, n+10)
    for i := range cells {
        cells[i] = 2
    }
    for j := range digits {
        carry := 0
        for i := len(cells); i > 0; i-- {
            v := 10*cells[i-1]+carry*i
            cells[i-1] = v%(2*i-1)
            carry = v/(2*i-1)
        }
        cells[0] = carry%10
        digits[j] = carry/10
        if digits[j] == 10 {
            at := j-1
            for digits[at] == 9 {
                digits[at] = 0
                at--
            }
            digits[at]++
            digits[j] = 0
        }
    }
    for j, digit := range digits[:n] {
        fmt.Print(digit)
        if j%10 == 9 {
            fmt.Printf("\t:%d\n", j+1)
        }
    }
}

func fib(n int) int {
    if n < 2 {
        return n
    }
    return fib(n-1) + fib(n-2)
}

func lifetime(n int) int {
    var items []*int
    total := 0
    for i := range n {
        for j := range 128 {
            item := (128*i+j)%97
            items = append(items, &item)
        }
        for len(items) > 0 {
            last := len(items)-1
            total += *items[last]
            items[last] = nil
            items = items[:last]
        }
    }
    return total
}

func buildString(n int) int {
    var text strings.Builder
    for i := range n {
        if i%2 == 0 {
            text.WriteString("abcdefgh")
        } else {
            text.WriteString("xyz")
        }
    }
    data := text.String()
    total := 0
    for i := 0; i < len(data); i += 7 {
        total += int(data[i])
    }
    return total
}

func words(input string) int {
    counts := map[string]int{}
    for word := range strings.FieldsSeq(input) {
        counts[word]++
    }
    total := 0
    for _, count := range counts {
        total += count*count
    }
    return total
}

func checksum(data []int) int {
    total := 0
    for i, value := range data {
        total += value*(i%97+1)
    }
    return total
}

func values(n int) []int {
    var data []int
    for i := range n {
        data = append(data, i*7919%65521)
    }
    return data
}

func graph(n int) int {
    edges := make([]int, n)
    seen := make([]bool, n)
    for i := range n {
        edges[i] = (i*7919+17)%n
    }
    queue := []int{0}
    seen[0] = true
    for i := range n {
        v := queue[i]
        for _, next := range [2]int{(v+1)%n, edges[v]} {
            if !seen[next] {
                seen[next] = true
                queue = append(queue, next)
            }
        }
    }
    return checksum(queue)
}

func matrix(n int) int {
    data := values(n*n)
    var out []int
    for i := range n {
        for j := range n {
            total := 0
            for k := range n {
                total += data[i*n+k]*data[k*n+j]
            }
            out = append(out, total%65521)
        }
    }
    return checksum(out)
}

func main() {
    name := os.Args[1]
    n, err := strconv.Atoi(os.Args[2])
    if err != nil {
        panic(err)
    }
    read := func(kind string) []byte {
        data, err := os.ReadFile("target/"+kind+"-"+os.Args[2])
        if err != nil {
            panic(err)
        }
        return data
    }
    switch name {
    case "mandelbrot":
        mandelbrot(n)
    case "pidigits":
        pidigits(n)
    case "regexredux":
        regexredux(string(read("dna")))
    case "knucleotide":
        knucleotide(string(read("dna")))
    case "revcomp":
        revcomp(string(read("dna")))
    case "calls":
        fmt.Println(fib(n))
    case "strings":
        fmt.Println(buildString(n))
    case "words":
        fmt.Println(words(string(read("words"))))
    case "growth":
        fmt.Println(checksum(values(n)))
    case "sorting":
        data := values(n)
        slices.Sort(data)
        fmt.Println(checksum(data))
    case "matrix":
        fmt.Println(matrix(n))
    case "graph":
        fmt.Println(graph(n))
    case "lifetime":
        fmt.Println(lifetime(n))
    case "json":
        var data []int
        if err := json.Unmarshal(read("json"), &data); err != nil {
            panic(err)
        }
        fmt.Println(checksum(data))
    default:
        panic("unknown test")
    }
}
