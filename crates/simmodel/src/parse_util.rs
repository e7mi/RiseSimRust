// C# ParseUtil.cs 相当。失敗時は例外ではなく既定値を返す。

pub fn parse_int(s: &str, default: i32) -> i32 {
    s.trim().parse::<i32>().unwrap_or(default)
}

pub fn parse_int_zero(s: &str) -> i32 {
    parse_int(s, 0)
}

pub fn parse_opt_int(s: &str) -> Option<i32> {
    s.trim().parse::<i32>().ok()
}
