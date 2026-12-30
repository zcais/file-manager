//! pinyin crate API 实证 spike（v2）——按真实 API 面（plain/first_letter）验证关键行为
use pinyin::ToPinyin;

/// 逐字转换：返回 (全拼串, 首字母串)。非汉字原样保留
fn to_py(s: &str) -> (String, String) {
    let mut full = String::with_capacity(s.len() * 3);
    let mut initials = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch.to_pinyin() {
            Some(py) => {
                full.push_str(py.plain());
                initials.push_str(py.first_letter());
            }
            None => {
                full.push(ch);
                initials.push(ch);
            }
        }
    }
    (full.to_lowercase(), initials.to_lowercase())
}

fn main() {
    let cases = [
        "会议纪要",
        "报告2024final.docx",
        "重庆火锅",
        "长安街",
        "DeepSeek部署教程",
        "新建文本文档",
        "中国银行",
    ];
    for c in cases {
        let (full, ini) = to_py(c);
        println!("{:24} 全拼={} 首字母={}", c, full, ini);
    }
    // 关键行为确认：
    // 1. 非 ASCII 字符（中文标点、日文等）的原样保留
    let (f, i) = to_py("报告（终稿）");
    println!("中文括号: 全拼={} 首字母={}", f, i);
    // 2. 性能抽样：10 万次转换耗时（评估建库期全量转拼音的成本）
    let t0 = std::time::Instant::now();
    let mut sink = 0usize;
    for n in 0..100_000 {
        let (f, _) = to_py(&format!("文档{}.docx", n % 100));
        sink += f.len();
    }
    println!("10 万次转换: {:?} (sink={})", t0.elapsed(), sink);
}
