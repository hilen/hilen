int depth = Math.Max(6, int.Parse(args[0]));
int stretch = depth + 1;
Console.WriteLine($"stretch tree of depth {stretch}\t check: {new Node(stretch).Check()}");
var longLived = new Node(depth);
for (int d = 4; d <= depth; d += 2)
{
    int count = 1 << (depth - d + 4);
    long total = 0;
    for (int i = 0; i < count; i++)
        total += new Node(d).Check();
    Console.WriteLine($"{count}\t trees of depth {d}\t check: {total}");
}
Console.WriteLine($"long lived tree of depth {depth}\t check: {longLived.Check()}");

sealed class Node
{
    readonly Node left, right;

    public Node(int depth)
    {
        if (depth > 0)
        {
            left = new Node(depth - 1);
            right = new Node(depth - 1);
        }
    }

    public int Check() => left == null ? 1 : 1 + left.Check() + right.Check();
}
