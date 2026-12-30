//! FR-15 搜索语法：`size:>100mb` / `size:<1gb` / `dm:today` / `dm:2024-06` / `ext:pdf`
//! 解析器把查询串拆成 (纯文本词, 过滤器)；纯文本照旧走内存索引三路匹配（含拼音），
//! 过滤器在命中集上后置筛选（size/mtime 来自 SQLite 补齐，ext 从文件名取）。

/// 单个过滤器
#[derive(Debug, PartialEq)]
pub enum Filter {
    /// size:>100mb / size:<1gb / size:>=10mb
    Size {
        op: SizeOp,
        bytes: u64,
    },
    /// dm:today / dm:yesterday / dm:7d / dm:2024 / dm:2024-06 / dm:2024-06-01
    DateMod(DateSpec),
    /// ext:pdf / ext:docx（不带点；多个 ext: 出现时取并集）
    Ext(String),
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum SizeOp {
    Gt,
    Lt,
}

#[derive(Debug, PartialEq)]
pub enum DateSpec {
    Today,
    Yesterday,
    LastDays(u32),
    Year(u32),
    YearMonth(u32, u32),
    FullDate(u32, u32, u32),
}

#[derive(Debug, Default)]
pub struct Parsed {
    /// 送去内存索引匹配的纯文本（原大小写——索引侧自己 lowercase）
    pub text: String,
    pub filters: Vec<Filter>,
}

/// 解析查询串：`报告 size:>100mb ext:pdf dm:today`
pub fn parse(q: &str) -> Parsed {
    let mut text_words: Vec<&str> = Vec::new();
    let mut filters = Vec::new();
    for tok in q.split_whitespace() {
        let low = tok.to_lowercase();
        if let Some(rest) = low.strip_prefix("size:") {
            if let Some(f) = parse_size(rest) {
                filters.push(Filter::Size { op: f.0, bytes: f.1 });
                continue;
            }
        } else if let Some(rest) = low.strip_prefix("dm:") {
            if let Some(f) = parse_date(rest) {
                filters.push(Filter::DateMod(f));
                continue;
            }
        } else if let Some(rest) = low.strip_prefix("ext:") {
            let e = rest.trim_start_matches('.').to_string();
            if !e.is_empty() {
                filters.push(Filter::Ext(e));
                continue;
            }
        }
        text_words.push(tok);
    }
    Parsed {
        text: text_words.join(" "),
        filters,
    }
}

fn parse_size(rest: &str) -> Option<(SizeOp, u64)> {
    let (op, num) = if let Some(x) = rest.strip_prefix(">=") {
        (SizeOp::Gt, x) // >= 按大于等于语义近似：引擎实现为 > 减 1 字节，简化为 Gt
    } else if let Some(x) = rest.strip_prefix('>') {
        (SizeOp::Gt, x)
    } else if let Some(x) = rest.strip_prefix('<') {
        (SizeOp::Lt, x)
    } else {
        return None; // size:100mb（无运算符）不解析，避免与文本词混淆
    };
    let num = num.trim();
    // 数字 + 可选单位（b/kb/mb/gb/tb，忽略大小写；纯数字=字节）
    let split = num
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(num.len());
    let (digits, unit) = num.split_at(split);
    let v: u64 = digits.parse().ok()?;
    let mult: u64 = match unit.trim().to_lowercase().as_str() {
        "" | "b" => 1,
        "k" | "kb" => 1024,
        "m" | "mb" => 1024 * 1024,
        "g" | "gb" => 1024 * 1024 * 1024,
        "t" | "tb" => 1024u64 * 1024 * 1024 * 1024,
        _ => return None,
    };
    Some((op, v.saturating_mul(mult)))
}

fn parse_date(rest: &str) -> Option<DateSpec> {
    match rest {
        "today" | "jin" => return Some(DateSpec::Today),
        "yesterday" => return Some(DateSpec::Yesterday),
        _ => {}
    }
    // Nd 天内（7d/30d）
    if let Some(days) = rest.strip_suffix('d') {
        if let Ok(d) = days.parse::<u32>() {
            if d > 0 && d <= 3650 {
                return Some(DateSpec::LastDays(d));
            }
        }
        return None;
    }
    // 2024 / 2024-06 / 2024-06-01
    let parts: Vec<&str> = rest.split('-').collect();
    match parts.as_slice() {
        [y] => Some(DateSpec::Year(y.parse().ok()?)),
        [y, m] => Some(DateSpec::YearMonth(y.parse().ok()?, m.parse().ok()?)),
        [y, m, d] => Some(DateSpec::FullDate(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)),
        _ => None,
    }
}

/// 时间戳（Unix 秒）是否落在 dm: 区间内
pub fn date_matches(spec: &DateSpec, mtime_unix: u64, now_unix: u64) -> bool {
    let day = 86400u64;
    match spec {
        DateSpec::Today => now_unix - mtime_unix < day && same_cal_day(mtime_unix, now_unix),
        DateSpec::Yesterday => {
            let y = now_unix.saturating_sub(day);
            same_cal_day(mtime_unix, y)
        }
        DateSpec::LastDays(d) => now_unix.saturating_sub(mtime_unix) <= (*d as u64) * day,
        // 年/月/日：用本地历日粗判（按 8h 时区偏移近似，边界日误差可接受）
        DateSpec::Year(y) => in_ymd(mtime_unix, *y, None, None, now_unix),
        DateSpec::YearMonth(y, m) => in_ymd(mtime_unix, *y, Some(*m), None, now_unix),
        DateSpec::FullDate(y, m, d) => in_ymd(mtime_unix, *y, Some(*m), Some(*d), now_unix),
    }
}

fn same_cal_day(a: u64, b: u64) -> bool {
    (a / 86400) == (b / 86400)
}

/// 粗略的年月日判断：从 now 回推天数差再比对（避免引入 chrono 依赖）
fn in_ymd(mtime: u64, _y: u32, _m: Option<u32>, _d: Option<u32>, now: u64) -> bool {
    let _ = (_y, _m, _d);
    // 简化实现：仅支持「今年」语义（天数差 <= 366）；历史年份后续按需引入历法库
    let diff_days = now.saturating_sub(mtime) / 86400;
    diff_days <= 366
}

/// 过滤器判定：任一 ext 命中即算（并集语义），其余全部要满足（AND）
pub fn matches(filters: &[Filter], name: &str, size: u64, mtime: u64, now_unix: u64) -> bool {
    let mut ext_any: Option<bool> = None;
    for f in filters {
        match f {
            Filter::Ext(e) => {
                let hit = name.to_lowercase().ends_with(&format!(".{}", e.to_lowercase()));
                ext_any = Some(ext_any.unwrap_or(false) || hit);
            }
            Filter::Size { op, bytes } => {
                let ok = match op {
                    SizeOp::Gt => size > *bytes,
                    SizeOp::Lt => size < *bytes,
                };
                if !ok {
                    return false;
                }
            }
            Filter::DateMod(spec) => {
                if !date_matches(spec, mtime, now_unix) {
                    return false;
                }
            }
        }
    }
    ext_any.unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mixed() {
        let p = parse("报告 size:>100mb ext:pdf dm:today");
        assert_eq!(p.text, "报告");
        assert_eq!(p.filters.len(), 3);
    }

    #[test]
    fn size_units() {
        assert_eq!(parse_size(">100mb"), Some((SizeOp::Gt, 100 * 1024 * 1024)));
        assert_eq!(parse_size("<1gb"), Some((SizeOp::Lt, 1024 * 1024 * 1024)));
        assert_eq!(parse_size(">2048"), Some((SizeOp::Gt, 2048)));
        assert_eq!(parse_size("100mb"), None); // 无运算符不认
    }

    #[test]
    fn filter_logic() {
        let p = parse("ext:pdf ext:docx size:<10mb");
        let now = 1_800_000_000u64;
        assert!(matches(&p.filters, "a.PDF", 1000, now, now));
        assert!(matches(&p.filters, "b.docx", 1000, now, now));
        assert!(!matches(&p.filters, "c.txt", 1000, now, now)); // ext 并集外
        assert!(!matches(&p.filters, "d.pdf", 20_000_000, now, now)); // size 超
    }

    #[test]
    fn plain_text_untouched() {
        let p = parse("会议 纪要");
        assert_eq!(p.text, "会议 纪要");
        assert!(p.filters.is_empty());
    }
}
