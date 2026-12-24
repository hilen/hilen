int n = int.Parse(args[0]);
int[] order = Enumerable.Range(0, n).ToArray();
var perm = new int[n];
var count = new int[n];
int checksum = 0, maximum = 0, sign = 1, r = n;
while (true)
{
    while (r > 1)
    {
        count[r - 1] = r;
        r--;
    }
    order.CopyTo(perm, 0);
    int flips = 0;
    while (perm[0] != 0)
    {
        Array.Reverse(perm, 0, perm[0] + 1);
        flips++;
    }
    maximum = Math.Max(maximum, flips);
    checksum += sign * flips;
    sign = -sign;
    while (true)
    {
        if (r == n)
        {
            Console.WriteLine($"{checksum}\nPfannkuchen({n}) = {maximum}");
            return;
        }
        int first = order[0];
        for (int i = 0; i < r; i++)
            order[i] = order[i + 1];
        order[r] = first;
        if (--count[r] > 0)
            break;
        r++;
    }
}
