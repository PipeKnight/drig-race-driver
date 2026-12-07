// 0x00AAA030: a forwarding overload that calls the full form (0xAA9530)
// with one zeroed one-byte policy object passed by value three times
// (the original reloads it for each copy; this build loads it once).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).

struct NoPolicy { char unused; };

void parse_full(int a, int b, int c, NoPolicy, NoPolicy, NoPolicy); // 0xAA9530

void parse_default(int a, int b, int c)
{
    NoPolicy none = { 0 };
    parse_full(a, b, c, none, none, none);
}
