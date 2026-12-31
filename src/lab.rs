//! 병원 EMR 검사결과 표(클립보드 텍스트)를 분석해 경과기록용 `Lab.` 요약 문구로 변환한다.

use anyhow::{Result, bail};

/// 변환된 Lab. 요약 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabSummary {
    pub text: String,
    pub rtf: String,
    pub html: String,
    pub item_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Unknown,
    Cbc,
    Diff,
    Electrolyte,
    Lft,
    Crp,
    Ua,
    Ua1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flag {
    None,
    High,
    Low,
}

impl Flag {
    fn arrow(self) -> &'static str {
        match self {
            Flag::None => "",
            Flag::High => "↑",
            Flag::Low => "↓",
        }
    }
}

#[derive(Debug, Default, Clone)]
struct Columns {
    code: Option<usize>,
    name: Option<usize>,
    result: Option<usize>,
    hl: Option<usize>,
    reference: Option<usize>,
    unit: Option<usize>,
}

#[derive(Debug, Default)]
struct ParsedLab {
    wbc: Option<String>,
    hb: Option<String>,
    plt: Option<String>,
    seg: Option<String>,
    na: Option<String>,
    k: Option<String>,
    cl: Option<String>,
    albu: Option<String>,
    tchol: Option<String>,
    tg: Option<String>,
    ot: Option<String>,
    pt: Option<String>,
    bun: Option<String>,
    scr: Option<String>,
    crp: Option<String>,
    nitrite: Option<String>,
    ua_rbc: Option<String>,
    ua_wbc: Option<String>,
    ua_bacteria: Option<String>,
    ua_others: Vec<String>,
}

impl ParsedLab {
    fn item_count(&self) -> usize {
        let opts = [
            &self.wbc,
            &self.hb,
            &self.plt,
            &self.seg,
            &self.na,
            &self.k,
            &self.cl,
            &self.albu,
            &self.tchol,
            &self.tg,
            &self.ot,
            &self.pt,
            &self.bun,
            &self.scr,
            &self.crp,
            &self.nitrite,
            &self.ua_rbc,
            &self.ua_wbc,
            &self.ua_bacteria,
        ];
        opts.iter().filter(|o| o.is_some()).count() + self.ua_others.len()
    }

    fn format(&self) -> String {
        let mut lines = vec!["Lab.".to_string()];

        if self.wbc.is_some() || self.hb.is_some() || self.plt.is_some() {
            lines.push(format!(
                "CBC: {} - {} - {}",
                self.wbc.as_deref().unwrap_or("?"),
                self.hb.as_deref().unwrap_or("?"),
                self.plt.as_deref().unwrap_or("?"),
            ));
        }

        if let Some(seg) = &self.seg {
            lines.push(format!("Seg: {seg}"));
        }

        if self.na.is_some() || self.k.is_some() || self.cl.is_some() {
            lines.push(format!(
                "Electrolyte: {} - {} - {}",
                self.na.as_deref().unwrap_or("?"),
                self.k.as_deref().unwrap_or("?"),
                self.cl.as_deref().unwrap_or("?"),
            ));
        }

        let mut lipids = Vec::new();
        if let Some(v) = &self.albu {
            lipids.push(format!("sAlbu = {v}"));
        }
        if let Some(v) = &self.tchol {
            lipids.push(format!("tChol = {v}"));
        }
        if let Some(v) = &self.tg {
            lipids.push(format!("TG = {v}"));
        }
        if !lipids.is_empty() {
            lines.push(lipids.join(", "));
        }

        if self.ot.is_some() || self.pt.is_some() {
            lines.push(format!(
                "OT/PT = {} / {}",
                self.ot.as_deref().unwrap_or("?"),
                self.pt.as_deref().unwrap_or("?"),
            ));
        }

        if self.bun.is_some() || self.scr.is_some() {
            lines.push(format!(
                "BUN/sCr = {} / {}",
                self.bun.as_deref().unwrap_or("?"),
                self.scr.as_deref().unwrap_or("?"),
            ));
        }

        if let Some(crp) = &self.crp {
            lines.push(format!("CRP = {crp}"));
        }

        let mut ua_micro = Vec::new();
        if let Some(v) = &self.ua_rbc {
            ua_micro.push(v.clone());
        }
        if let Some(v) = &self.ua_wbc {
            ua_micro.push(v.clone());
        }
        if let Some(v) = &self.ua_bacteria {
            ua_micro.push(v.clone());
        }
        for other in &self.ua_others {
            ua_micro.push(other.clone());
        }
        if self.nitrite.is_some() || !ua_micro.is_empty() {
            let mut parts = Vec::new();
            if let Some(nit) = &self.nitrite {
                parts.push(nit.clone());
            }
            let joined = match (parts.is_empty(), ua_micro.is_empty()) {
                (false, false) => format!("{}, {}", parts.join(" "), ua_micro.join(" ")),
                (false, true) => parts.join(" "),
                (true, false) => ua_micro.join(" "),
                (true, true) => String::new(),
            };
            if !joined.is_empty() {
                lines.push(format!("U/A: {joined}"));
            }
        }

        lines.join("\r\n")
    }
}

/// 클립보드의 EMR 검사결과 표 문자열을 분석해 경과기록용 `Lab.` 요약을 만든다.
pub fn summarize(raw: &str) -> Result<LabSummary> {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let use_tab = normalized.lines().any(|l| l.contains('\t'));
    let rows: Vec<Vec<String>> = normalized
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| split_row(line, use_tab))
        .collect();

    if rows.is_empty() {
        bail!("클립보드에 복사된 검사결과 표가 없습니다.\nEMR에서 검사결과 표를 선택한 뒤 Ctrl+C로 복사하고 다시 실행하세요.");
    }

    let mut cols = detect_header_columns(&rows).unwrap_or_else(|| infer_columns(&rows));
    let mut section = Section::Unknown;
    let mut parsed = ParsedLab::default();

    for row in &rows {
        let joined = row.join(" ");
        if let Some(sec) = detect_section_header(&joined) {
            section = sec;
            continue;
        }
        if is_column_header_row(row) {
            cols = detect_header_columns(std::slice::from_ref(row)).unwrap_or(cols);
            continue;
        }

        let code = cols.code.and_then(|i| row.get(i)).map(|s| s.trim()).unwrap_or("");
        let name = cols.name.and_then(|i| row.get(i)).map(|s| s.trim()).unwrap_or("");
        let result_raw = cols.result.and_then(|i| row.get(i)).map(|s| s.trim()).unwrap_or("");
        let hl_raw = cols.hl.and_then(|i| row.get(i)).map(|s| s.trim()).unwrap_or("");
        let ref_raw = cols.reference.and_then(|i| row.get(i)).map(|s| s.trim()).unwrap_or("");
        let unit_raw = cols.unit.and_then(|i| row.get(i)).map(|s| s.trim()).unwrap_or("");

        if name.is_empty() && code.is_empty() {
            continue;
        }

        let (result_clean, inline_flag) = strip_inline_flag(result_raw);
        let flag = resolve_flag(hl_raw, inline_flag, &result_clean, ref_raw);

        let name_l = name.to_ascii_lowercase();
        let code_u = code.to_ascii_uppercase();
        let unit_l = unit_raw.to_ascii_lowercase();

        // U/A 및 U/A1 판정을 CBC보다 먼저 수행해 W.B.C / R.B.C 충돌을 막는다.
        let is_ua_context = matches!(section, Section::Ua | Section::Ua1)
            || code_u.contains("2253")
            || code_u.contains("2202")
            || unit_l.contains("/hpf")
            || unit_l.contains("/lpf");

        if is_ua_context {
            if name_l.contains("nitrite") || name.contains("아질산") {
                if let Some(nit) = format_nitrite(&result_clean) {
                    parsed.nitrite = Some(nit);
                }
                continue;
            }
            if is_urine_rbc(&name_l) {
                parsed.ua_rbc = format_urine_cell("RBC", &result_clean);
                continue;
            }
            if is_urine_wbc(&name_l) {
                parsed.ua_wbc = format_urine_cell("WBC", &result_clean);
                continue;
            }
            if name_l.contains("bacteria") || name.contains("세균") {
                parsed.ua_bacteria = format_urine_bacteria(&result_clean);
                continue;
            }
            if name_l.contains("others")
                || name_l.contains("casts")
                || name_l.contains("crystals")
            {
                if let Some(finding) = format_urine_other(&result_clean)
                    && !parsed.ua_others.contains(&finding)
                {
                    parsed.ua_others.push(finding);
                }
                continue;
            }
            continue;
        }

        // 결과가 비어 있는 소제목/항목은 건너뛴다.
        if result_clean.is_empty() {
            continue;
        }

        // CBC
        if code_u.contains("D0002010")
            || ((name_l.contains("wbc") || name.contains("백혈구"))
                && !name.contains("백분율")
                && !name_l.contains("diff"))
        {
            parsed.wbc = Some(format_wbc(&result_clean, flag));
            continue;
        }
        if code_u.contains("D0002050")
            || ((name_l.contains("hemoglobin")
                || name_l.contains("hmoglobin")
                || name.contains("혈색소")
                || is_exact_token(&name_l, "hb"))
                && !name_l.contains("hba1c")
                && !name.contains("당화"))
        {
            parsed.hb = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if code_u.contains("D0002070")
            || name_l.contains("platelet")
            || is_exact_token(&name_l, "plt")
            || name.contains("혈소판")
        {
            parsed.plt = Some(format_platelet(&result_clean, flag));
            continue;
        }

        // Diff (Seg.Neutro)
        if !name_l.contains("stab")
            && !name_l.contains("band")
            && (name_l.contains("seg.neutro")
                || name_l.contains("seg neutro")
                || name_l.contains("segmented")
                || name_l.contains("neutrophil")
                || name.contains("호중구")
                || is_exact_token(&name_l, "seg"))
        {
            parsed.seg = Some(format_seg(&result_clean, flag));
            continue;
        }

        // Electrolyte (코드 우선, 이름이 '전해질[화학반응-...'으로 잘려 있어도 참고치로 판별)
        if code_u.contains("D2800020")
            || name_l.contains("sodium")
            || name.contains("나트륨")
            || name_l.contains("(na)")
            || is_exact_token(&name_l, "na")
            || (matches!(section, Section::Electrolyte) && ref_matches(ref_raw, 125.0..=140.0, 140.0..=155.0))
            || (name.contains("전해질") && ref_matches(ref_raw, 125.0..=140.0, 140.0..=155.0))
        {
            parsed.na = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if code_u.contains("D2800060")
            || name_l.contains("potassium")
            || name.contains("칼륨")
            || name_l.contains("(k)")
            || is_exact_token(&name_l, "k")
            || ((matches!(section, Section::Electrolyte) || name.contains("전해질"))
                && ref_matches(ref_raw, 2.5..=4.2, 4.5..=6.0))
        {
            parsed.k = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if code_u.contains("D2800030")
            || name_l.contains("chloride")
            || name.contains("염소")
            || name_l.contains("(cl)")
            || is_exact_token(&name_l, "cl")
            || ((matches!(section, Section::Electrolyte) || name.contains("전해질"))
                && ref_matches(ref_raw, 90.0..=102.0, 102.0..=115.0))
        {
            parsed.cl = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }

        // LFT: Albumin, Total Cholesterol, TG, AST(SGOT), ALT(SGPT), BUN, sCr
        if code_u.contains("D1880") || name.contains("알부민") || name_l.contains("albumin") {
            parsed.albu = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if code_u.contains("D2611")
            || ((name.contains("총콜레스테")
                || name.contains("콜레스테롤")
                || name_l.contains("total cholesterol")
                || name_l.contains("t-chol")
                || name_l.contains("tchol"))
                && !name_l.contains("hdl")
                && !name_l.contains("ldl"))
        {
            parsed.tchol = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if code_u.contains("D2263")
            || ((name.contains("트리글리세라이드")
                || name.contains("중성지방")
                || name_l.contains("triglyceride")
                || name.contains("지질")
                || is_exact_token(&name_l, "tg"))
                && !name_l.contains("hdl")
                && !name_l.contains("ldl")
                && !name.contains("콜레스테"))
        {
            parsed.tg = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if code_u.contains("D1860")
            || name_l.contains("sgot")
            || is_exact_token(&name_l, "ast")
            || is_exact_token(&name_l, "got")
            || name_l.contains("ast (")
            || name_l.contains("ast(")
        {
            parsed.ot = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if code_u.contains("D1850")
            || name_l.contains("sgpt")
            || is_exact_token(&name_l, "alt")
            || is_exact_token(&name_l, "gpt")
            || name_l.contains("alt (")
            || name_l.contains("alt(")
        {
            parsed.pt = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if code_u.contains("D2300")
            || name.contains("요소질소")
            || is_exact_token(&name_l, "bun")
            || name_l.contains("bun ")
        {
            parsed.bun = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
        if (code_u.contains("D2280")
            || name.contains("크레아티닌")
            || name_l.contains("creatinine")
            || is_exact_token(&name_l, "scr"))
            && !name.contains("소변")
            && !name_l.contains("urine")
            && !name_l.contains("clearance")
        {
            parsed.scr = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }

        // CRP
        if code_u.contains("0113")
            || name.contains("반응성단백")
            || name_l.contains("crp")
        {
            parsed.crp = Some(format_numeric_with_flag(&result_clean, flag));
            continue;
        }
    }

    let item_count = parsed.item_count();
    if item_count == 0 {
        bail!("클립보드 텍스트에서 요약할 EMR 검사 항목을 찾지 못했습니다.\nCBC, Electrolyte, LFT, CRP, U/A 등이 포함된 검사결과 표를 복사해 주세요.");
    }

    let text = parsed.format();
    let rtf = build_rtf(&text);
    let html = build_cf_html(&text);
    Ok(LabSummary {
        text,
        rtf,
        html,
        item_count,
    })
}

/// 한 줄을 `(구간, 빨간색 강조 여부)`로 나눈다.
/// 공백·쉼표·세미콜론으로 구분된 토큰 중 `↑` 또는 `↓`로 끝나는 수치만 강조한다.
fn split_highlight_segments(line: &str) -> Vec<(&str, bool)> {
    let mut segments = Vec::new();
    let mut normal_start = 0;
    let mut idx = 0;
    let bytes = line.as_bytes();

    while idx < bytes.len() {
        let ch = line[idx..].chars().next().unwrap();
        if ch.is_whitespace() || ch == ',' || ch == ';' {
            idx += ch.len_utf8();
            continue;
        }
        let tok_start = idx;
        while idx < bytes.len() {
            let c = line[idx..].chars().next().unwrap();
            if c.is_whitespace() || c == ',' || c == ';' {
                break;
            }
            idx += c.len_utf8();
        }
        let tok = &line[tok_start..idx];
        if tok.ends_with('↑') || tok.ends_with('↓') {
            if tok_start > normal_start {
                segments.push((&line[normal_start..tok_start], false));
            }
            segments.push((tok, true));
            normal_start = idx;
        }
    }
    if normal_start < line.len() {
        segments.push((&line[normal_start..], false));
    }
    segments
}

/// 화살표(`↑`/`↓`)가 붙은 수치만 빨간색(`\cf2`)으로, 나머지는 모두 명시적 검은색(`\cf1`)으로 표시한 RTF 문자열을 생성한다.
///
/// 일부 병원 EMR의 RichEdit/Delphi/PowerBuilder 컨트롤은 `{\cf1 ...}`의 닫는 중괄호 `}`만으로
/// 기본 색(`\cf0`)을 복구하지 못해 이후 텍스트까지 빨간색이 번진다.
/// 따라서 색상 테이블에 검은색(`\cf1`)과 빨간색(`\cf2`)을 모두 명시하고 매 전환 및 매 줄마다 `\cf1 `로 복귀한다.
fn build_rtf(plain: &str) -> String {
    let mut out = String::from(
        r"{\rtf1\ansi\ansicpg949\deff0{\fonttbl{\f0\fnil\fcharset129 \'b8\'bc\'c0\'ba \'b0\'ed\'b5\'f1;}}{\colortbl ;\red0\green0\blue0;\red220\green38\blue38;}\uc1\pard\cf1 ",
    );
    for (i, line) in plain.split("\r\n").enumerate() {
        if i > 0 {
            out.push_str("\\par\r\n\\cf1 ");
        }
        for (seg, highlight) in split_highlight_segments(line) {
            if highlight {
                out.push_str("\\cf2 ");
                push_rtf_escaped(&mut out, seg);
                out.push_str("\\cf1 ");
            } else {
                push_rtf_escaped(&mut out, seg);
            }
        }
    }
    out.push_str("\\cf1 }");
    out
}

fn push_rtf_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            c if c.is_ascii() => out.push(c),
            c => {
                let mut units = [0u16; 2];
                for &mut u in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{}?", u as i16));
                }
            }
        }
    }
}

/// 화살표(`↑`/`↓`)가 붙은 수치만 빨간색으로, 나머지는 명시적 검은색으로 표시한 Windows `CF_HTML` 문자열을 생성한다.
fn build_cf_html(plain: &str) -> String {
    let mut body = String::from("<div style=\"color:#000000;\">");
    for (i, line) in plain.split("\r\n").enumerate() {
        if i > 0 {
            body.push_str("<br>");
        }
        for (seg, highlight) in split_highlight_segments(line) {
            if highlight {
                body.push_str("<span style=\"color:#dc2626;\">");
                push_html_escaped(&mut body, seg);
                body.push_str("</span>");
            } else {
                body.push_str("<span style=\"color:#000000;\">");
                push_html_escaped(&mut body, seg);
                body.push_str("</span>");
            }
        }
    }
    body.push_str("</div>");

    let prefix = "<html><body>\r\n<!--StartFragment-->";
    let suffix = "<!--EndFragment-->\r\n</body></html>";
    let header_dummy = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
        0, 0, 0, 0
    );
    let start_html = header_dummy.len();
    let start_fragment = start_html + prefix.len();
    let end_fragment = start_fragment + body.len();
    let end_html = end_fragment + suffix.len();

    format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n{prefix}{body}{suffix}"
    )
}

fn push_html_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

fn split_row(line: &str, use_tab: bool) -> Vec<String> {
    if use_tab {
        line.split('\t').map(|s| s.trim().to_string()).collect()
    } else {
        // 탭이 없으면 2개 이상 연속 공백으로 열을 나눈다.
        let mut cells = Vec::new();
        let mut start = 0;
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b' ' {
                let space_start = i;
                while i < bytes.len() && bytes[i] == b' ' {
                    i += 1;
                }
                if i - space_start >= 2 {
                    cells.push(line[start..space_start].trim().to_string());
                    start = i;
                }
            } else {
                i += 1;
            }
        }
        cells.push(line[start..].trim().to_string());
        cells
    }
}

fn is_column_header_row(row: &[String]) -> bool {
    let joined = row.join(" ");
    joined.contains("검사명칭")
        || joined.contains("검사명")
        || (joined.contains("결과") && joined.contains("참고치"))
}

fn detect_section_header(joined: &str) -> Option<Section> {
    let upper = joined.to_ascii_uppercase();
    if !upper.contains("[RO]") && !upper.contains("COMPLETE BLOOD") && !upper.contains("DIFFERENT COUNT") && !upper.contains("ROUTINE URINALYSIS") {
        return None;
    }
    if upper.contains("U/A1") || upper.contains("UA1") || upper.contains("SEDIMENT") {
        Some(Section::Ua1)
    } else if upper.contains("U/A") || upper.contains("URINALYSIS") {
        Some(Section::Ua)
    } else if upper.contains("CBC") {
        Some(Section::Cbc)
    } else if upper.contains("DIFFERENT") {
        Some(Section::Diff)
    } else if upper.contains("ELEC") || joined.contains("전해질") {
        Some(Section::Electrolyte)
    } else if upper.contains("LFT") {
        Some(Section::Lft)
    } else if upper.contains("CRP") {
        Some(Section::Crp)
    } else {
        None
    }
}

fn detect_header_columns(rows: &[Vec<String>]) -> Option<Columns> {
    let header = rows.iter().find(|r| is_column_header_row(r))?;
    let mut cols = Columns::default();
    let mut prev_col = None;

    for (i, cell) in header.iter().enumerate() {
        let c = cell.trim();
        let cl = c.to_ascii_lowercase();
        if c.contains("검사코드") || c == "코드" {
            cols.code = Some(i);
        } else if c.contains("검사명") || c.contains("항목") {
            cols.name = Some(i);
        } else if c.contains("직전") || c.contains("이전") {
            prev_col = Some(i);
        } else if c == "결과" || c.contains("검사결과") || cl == "result" {
            cols.result = Some(i);
        } else if cl == "h/l" || cl == "hl" || c.contains("판정") {
            cols.hl = Some(i);
        } else if c.contains("참고치") || c.contains("참고") || cl.contains("ref") {
            cols.reference = Some(i);
        } else if c.contains("단위") || cl == "unit" {
            cols.unit = Some(i);
        }
    }

    if cols.result.is_none()
        && let (Some(name_i), Some(ref_i)) = (cols.name, cols.reference)
    {
        let start = prev_col.map(|p| p + 1).unwrap_or(name_i + 1);
        let end = cols.hl.unwrap_or(ref_i);
        if end > start {
            cols.result = Some(end - 1);
        }
    }
    if cols.name.is_some() && cols.result.is_some() {
        Some(cols)
    } else {
        None
    }
}

fn infer_columns(rows: &[Vec<String>]) -> Columns {
    let max_cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut code_votes = vec![0usize; max_cols];
    let mut ref_votes = vec![0usize; max_cols];
    let mut unit_votes = vec![0usize; max_cols];
    let mut hl_votes = vec![0usize; max_cols];

    for row in rows {
        if row.len() < 2 || detect_section_header(&row.join(" ")).is_some() {
            continue;
        }
        for (i, cell) in row.iter().enumerate() {
            let c = cell.trim();
            if c.is_empty() {
                continue;
            }
            if looks_like_edi_code(c) {
                code_votes[i] += 1;
            }
            if looks_like_ref_range(c) {
                ref_votes[i] += 1;
            }
            if looks_like_unit(c) {
                unit_votes[i] += 1;
            }
            if parse_hl_flag(c) != Flag::None {
                hl_votes[i] += 1;
            }
        }
    }

    let best_col = |votes: &[usize]| -> Option<usize> {
        votes
            .iter()
            .enumerate()
            .filter(|(_, v)| **v > 0)
            .max_by_key(|(_, v)| **v)
            .map(|(i, _)| i)
    };

    let code = best_col(&code_votes);
    let name = code.map(|c| c + 1).or_else(|| if max_cols >= 2 { Some(0) } else { None });
    let reference = best_col(&ref_votes);
    let unit = best_col(&unit_votes);

    let mut hl = best_col(&hl_votes).filter(|&i| Some(i) != reference && Some(i) != name && Some(i) != code);
    let end_col = reference.or(unit).unwrap_or(max_cols);

    if hl.is_none()
        && let Some(n) = name
        && reference.is_some()
        && end_col >= n + 4
    {
        // name | 직전결과 | 결과 | H/L(비어 있을 수 있음) | 참고치
        hl = Some(end_col - 1);
    }

    let result = match (name, hl.or(reference).or(unit)) {
        (Some(n), Some(bound)) if bound > n + 1 => Some(bound - 1),
        (Some(n), _) if n + 1 < max_cols => Some(n + 1),
        _ => None,
    };

    Columns { code, name, result, hl, reference, unit }
}

fn looks_like_edi_code(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 4 || t.len() > 14 {
        return false;
    }
    let bytes = t.as_bytes();
    let starts_valid = bytes[0] == b'D' || bytes[0] == b'd' || bytes[0] == b'-';
    let has_digits = bytes.iter().filter(|b| b.is_ascii_digit()).count() >= 3;
    let chars_valid = bytes.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-');
    starts_valid && has_digits && chars_valid
}

fn looks_like_ref_range(s: &str) -> bool {
    let t = s.trim();
    if t.eq_ignore_ascii_case("not found") {
        return true;
    }
    parse_ref_range(t).is_some()
}

fn looks_like_unit(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    matches!(l.as_str(), "%" | "g/dl" | "mg/dl" | "mmol/l" | "u/l" | "iu/l" | "fl" | "pg" | "/hpf" | "/lpf")
        || l.contains("10^")
        || l.contains("μl")
        || l.contains("ul")
}

fn is_exact_token(text: &str, token: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case(token))
}

fn strip_inline_flag(raw: &str) -> (String, Flag) {
    let mut s = raw.trim().to_string();
    let mut flag = Flag::None;
    for (suffix, f) in [
        ("▲", Flag::High),
        ("↑", Flag::High),
        ("▼", Flag::Low),
        ("↓", Flag::Low),
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.trim().to_string();
            flag = f;
            break;
        }
    }
    if flag == Flag::None
        && let Some((head, tail)) = s.rsplit_once(' ')
    {
        let tf = parse_hl_flag(tail);
        if tf != Flag::None {
            s = head.trim().to_string();
            flag = tf;
        }
    }
    (s, flag)
}

fn parse_hl_flag(s: &str) -> Flag {
    match s.trim().to_ascii_uppercase().as_str() {
        "H" | "HIGH" | "HH" | "▲" | "↑" | "△" => Flag::High,
        "L" | "LOW" | "LL" | "▼" | "↓" | "▽" => Flag::Low,
        _ => Flag::None,
    }
}

fn resolve_flag(hl_raw: &str, inline_flag: Flag, result_clean: &str, ref_raw: &str) -> Flag {
    let from_col = parse_hl_flag(hl_raw);
    if from_col != Flag::None {
        return from_col;
    }
    if inline_flag != Flag::None {
        return inline_flag;
    }
    if let (Some(val), Some((low, high))) = (parse_number(result_clean), parse_ref_range(ref_raw)) {
        if val > high {
            return Flag::High;
        }
        if val < low {
            return Flag::Low;
        }
    }
    Flag::None
}

fn parse_number(s: &str) -> Option<f64> {
    let cleaned: String = s
        .trim()
        .replace(',', "")
        .trim_start_matches(['<', '>', '=', ' '])
        .to_string();
    cleaned.parse::<f64>().ok()
}

fn parse_ref_range(s: &str) -> Option<(f64, f64)> {
    let t = s.trim();
    let sep = if t.contains('~') {
        '~'
    } else if t.contains(" - ") {
        return t
            .split_once(" - ")
            .and_then(|(a, b)| Some((parse_number(a)?, parse_number(b)?)));
    } else {
        return None;
    };
    let (a, b) = t.split_once(sep)?;
    Some((parse_number(a)?, parse_number(b)?))
}

fn ref_matches(
    ref_raw: &str,
    low_range: std::ops::RangeInclusive<f64>,
    high_range: std::ops::RangeInclusive<f64>,
) -> bool {
    let Some((lo, hi)) = parse_ref_range(ref_raw) else {
        return false;
    };
    low_range.contains(&lo) && high_range.contains(&hi)
}

fn format_numeric_with_flag(val: &str, flag: Flag) -> String {
    let cleaned = val.trim().replace(',', "");
    format!("{cleaned}{}", flag.arrow())
}

fn format_wbc(val: &str, flag: Flag) -> String {
    if let Some(num) = parse_number(val) {
        let count = if num < 100.0 {
            (num * 1000.0).round() as i64
        } else {
            num.round() as i64
        };
        format!("{count}{}", flag.arrow())
    } else {
        format_numeric_with_flag(val, flag)
    }
}

fn format_platelet(val: &str, flag: Flag) -> String {
    if let Some(num) = parse_number(val) {
        let k = if num >= 1000.0 { num / 1000.0 } else { num };
        let text = if (k - k.round()).abs() < 0.05 {
            format!("{}k", k.round() as i64)
        } else {
            format!("{k:.1}k")
        };
        format!("{text}{}", flag.arrow())
    } else {
        format_numeric_with_flag(val, flag)
    }
}

fn format_seg(val: &str, flag: Flag) -> String {
    let cleaned = val.trim().trim_end_matches('%').trim();
    format!("{cleaned}%{}", flag.arrow())
}

fn format_nitrite(val: &str) -> Option<String> {
    let t = val.trim();
    if t.is_empty() {
        return None;
    }
    let tl = t.to_ascii_lowercase();
    let norm = match tl.as_str() {
        "+" | "(+)" | "pos" | "positive" | "양성" => "(+)",
        "-" | "(-)" | "neg" | "negative" | "음성" => "(-)",
        "+/-" | "(+/-)" | "±" | "trace" => "(+/-)",
        _ => {
            if tl.contains("pos") || tl.contains("양성") || tl.contains('+') {
                "(+)"
            } else if tl.contains("neg") || tl.contains("음성") || tl.contains('-') {
                "(-)"
            } else {
                return None;
            }
        }
    };
    Some(format!("nitrite {norm}"))
}

fn is_urine_rbc(name_l: &str) -> bool {
    name_l.contains("r.b.c") || name_l == "rbc" || name_l.contains("rbc ")
}

fn is_urine_wbc(name_l: &str) -> bool {
    name_l.contains("w.b.c") || name_l == "wbc" || name_l.contains("wbc ")
}

fn format_urine_cell(label: &str, val: &str) -> Option<String> {
    let t = val.trim();
    if t.is_empty() {
        return None;
    }
    let tl = t.to_ascii_lowercase();
    if matches!(tl.as_str(), "not found" | "none" | "-" | "(-)" | "0" | "0-0" | "0~0") {
        return None;
    }
    if tl.contains("many")
        || tl.contains("다수")
        || tl.contains("tntc")
        || tl.contains("packed")
        || tl.contains("full")
        || tl.contains("++")
    {
        return Some(format!("{label} 다수"));
    }
    if tl.contains("few") || tl.contains("소수") || tl.contains("rare") || tl == "+" {
        return Some(format!("{label} 소수"));
    }
    if let Some(gt) = t.strip_prefix('>').or_else(|| t.strip_prefix("≥")) {
        if let Some(n) = parse_number(gt) {
            return Some(if n >= 5.0 {
                format!("{label} 다수")
            } else {
                format!("{label} 소수")
            });
        }
    }
    // "2-3", "3-5", "5-7", "0-1" 등에서 상한값 추출 (5 초과면 다수, 1~5면 소수)
    let max_val = t
        .split(['-', '~', ' '])
        .filter_map(parse_number)
        .fold(None::<f64>, |acc, n| Some(acc.map_or(n, |m| m.max(n))));

    match max_val {
        Some(n) if n <= 0.0 => None,
        Some(n) if n > 5.0 => Some(format!("{label} 다수")),
        Some(_) => Some(format!("{label} 소수")),
        None => Some(format!("{label} 소수")),
    }
}

fn format_urine_bacteria(val: &str) -> Option<String> {
    let t = val.trim();
    if t.is_empty() {
        return None;
    }
    let tl = t.to_ascii_lowercase();
    if matches!(tl.as_str(), "not found" | "none" | "-" | "(-)" | "negative") {
        return None;
    }
    if tl.contains("many")
        || tl.contains("다수")
        || tl.contains("abundant")
        || tl.contains("++")
    {
        Some("bacteria 다수".to_string())
    } else {
        Some("bacteria 있음".to_string())
    }
}

fn format_urine_other(val: &str) -> Option<String> {
    let t = val.trim().trim_matches(|c| c == '(' || c == ')').trim();
    if t.is_empty() {
        return None;
    }
    let tl = t.to_ascii_lowercase();
    if matches!(tl.as_str(), "not found" | "none" | "-" | "(-)") {
        return None;
    }
    Some(format!("{t} 있음"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREENSHOT_TABLE_WITH_HEADER: &str = "\
검사코드\t검사명칭\t직전결과\t결과\tH/L\t참고치\t단위
완료\t[RO] CBC(본원) - CBC(본원)\t\t\t\t\t
D0002050-\tHmoglobin\t11.1\t11.2\t\t11.0 ~ 15.0\tg/dL
D0002040-\tHematocrit\t34.5\t33.9\t\t33.0 ~ 45.0\t%
D0002030-\tRBC Count\t3.71\t3.66\t▼\t3.70 ~ 4.70\t10^6/μL
D0002010-\tWBC Count\t12.82\t13.86\t▲\t4.00 ~ 10.00\t10^3/μL
D0002070-\tPlatelet Count\t344\t372\t▲\t150 ~ 370\t10^3/μL
완료\t[RO] DIFFERENT - Different count(Blood)(본원)\t\t\t\t\t
D0013-1\tSeg.Neutro\t70.3\t72.2\t▲\t40.0 ~ 70.0\t%
완료\t[RO] ELEC3 - Electrolyte(본원)\t\t\t\t\t
D2800020-\t전해질[화학반응-장비측\t153\t139\t\t136 ~ 145\tmmol/l
D2800060-\t전해질[화학반응-장비측\t2.5\t4.3\t\t3.5 ~ 5.1\tmmol/l
D2800030-\t전해질[화학반응-장비측\t115\t102\t\t98 ~ 107\tmmol/l
완료\t[RO] LFT1 - LFT(본원)\t\t\t\t\t
D2611-1\t콜레스테롤-총콜레스테\t97\t112\t\t0 ~ 199\tmg/dL
D1880-1\t알부민[화학반응-장비측\t3.5\t3.4\t▼\t3.5 ~ 5.2\tg/dL
D2263-1\t지질[화학반응-장비측정\t183\t140\t\t0 ~ 149\tmg/dL
D1860-1\tAST (SGOT) [화학반응-\t15\t7\t\t0 ~ 40\tU/L
D1850-1\tALT (SGPT) [화학반응-\t11\t7\t\t0 ~ 41\tU/L
D2300-1\t요소질소[NPN포함][화\t11.8\t6.4\t\t6 ~ 20\tmg/dL
D2280-1\t크레아티닌[화학반응-장\t0.5\t0.5\t\t0.5 ~ 0.9\tmg/dL
완료\t[RO] CRP(본원) - CRP(본원 정량)\t\t\t\t\t
-0113-1\tC-반응성단백-[정밀면ㅇ\t1.38\t0.91\t▲\t0.00 ~ 0.49\t
완료\t[RO] U/A(본원) - U/A(본원)\t\t\t\t\t
-2253-1\tNitrite\t(+)\t+\t\t\t
완료\t[RO] U/A1 - U/A1(본원)\t\t\t\t\t
-2202\tR.B.C\t(2-3)\t2-3\t\t0 ~ 3\t/HPF
-2202\tW.B.C\t(5-7)\t3-5\t\t0 ~ 3\t/HPF
-2202\tCasts\t\t\t\tNot Found\t/LPF
-2202\tBacteria\t(Bacteria are seen)\tBacteria are seen\t\tNot Found\t/HPF
-2202\tOthers\t\tyeast like cell\t\tNot Found\t/HPF";

    #[test]
    fn parses_screenshot_table_with_header() {
        let summary = summarize(SCREENSHOT_TABLE_WITH_HEADER).unwrap();
        assert_eq!(
            summary.text,
            "Lab.\r\n\
CBC: 13860↑ - 11.2 - 372k↑\r\n\
Seg: 72.2%↑\r\n\
Electrolyte: 139 - 4.3 - 102\r\n\
sAlbu = 3.4↓, tChol = 112, TG = 140\r\n\
OT/PT = 7 / 7\r\n\
BUN/sCr = 6.4 / 0.5\r\n\
CRP = 0.91↑\r\n\
U/A: nitrite (+), RBC 소수 WBC 소수 bacteria 있음 yeast like cell 있음"
        );
        assert_eq!(summary.item_count, 20);
    }

    #[test]
    fn parses_headerless_table_and_infers_hl_from_reference_range() {
        let raw = "\
D0002050-\tHmoglobin\t10.0\t9.3\t\t11.0 ~ 15.0\tg/dL
D0002010-\tWBC Count\t4.00\t3.51\t\t4.00 ~ 10.00\t10^3/μL
D0002070-\tPlatelet Count\t250\t228\t\t150 ~ 370\t10^3/μL
D0013-1\tSeg.Neutro\t60.0\t57.5\t\t40.0 ~ 70.0\t%
D2800020-\t전해질[화학반응-장비측\t140\t144\t\t136 ~ 145\tmmol/l
D2800060-\t전해질[화학반응-장비측\t4.0\t3.6\t\t3.5 ~ 5.1\tmmol/l
D2800030-\t전해질[화학반응-장비측\t102\t105\t\t98 ~ 107\tmmol/l
D2611-1\t콜레스테롤-총콜레스테\t100\t104\t\t0 ~ 199\tmg/dL
D1880-1\t알부민[화학반응-장비측\t3.6\t3.5\t\t3.5 ~ 5.2\tg/dL
D2263-1\t지질[화학반응-장비측정\t95\t93\t\t0 ~ 149\tmg/dL
D1860-1\tAST (SGOT) [화학반응-\t14\t13\t\t0 ~ 40\tU/L
D1850-1\tALT (SGPT) [화학반응-\t10\t8\t\t0 ~ 41\tU/L
D2300-1\t요소질소[NPN포함][화\t11.0\t10.5\t\t6 ~ 20\tmg/dL
D2280-1\t크레아티닌[화학반응-장\t0.8\t0.7\t\t0.5 ~ 0.9\tmg/dL
D0113-1\tC-반응성단백-[정밀면ㅇ\t0.30\t0.64\t\t0.00 ~ 0.49\t
D2253-1\tNitrite\t(-)\t-\t\t\t
D2202\tR.B.C\t(0-1)\t2-3\t\t0 ~ 3\t/HPF
D2202\tW.B.C\t(5-7)\t15-20\t\t0 ~ 3\t/HPF
D2202\tBacteria\t(Many)\tMany\t\tNot Found\t/HPF";

        let summary = summarize(raw).unwrap();
        assert_eq!(
            summary.text,
            "Lab.\r\n\
CBC: 3510↓ - 9.3↓ - 228k\r\n\
Seg: 57.5%\r\n\
Electrolyte: 144 - 3.6 - 105\r\n\
sAlbu = 3.5, tChol = 104, TG = 93\r\n\
OT/PT = 13 / 8\r\n\
BUN/sCr = 10.5 / 0.7\r\n\
CRP = 0.64↑\r\n\
U/A: nitrite (-), RBC 소수 WBC 다수 bacteria 다수"
        );
    }

    #[test]
    fn handles_partial_and_empty_inputs() {
        let partial = "검사코드\t검사명칭\t직전결과\t결과\tH/L\t참고치\t단위\n\
D0113-1\tC-반응성단백\t0.91\t4.27\t▲\t0.00 ~ 0.49\t";
        let s = summarize(partial).unwrap();
        assert_eq!(s.text, "Lab.\r\nCRP = 4.27↑");
        assert_eq!(s.item_count, 1);

        assert!(summarize("   \n\t  ").is_err());
        assert!(summarize("아무 의미 없는 일반 문장").is_err());
    }

    #[test]
    fn highlights_only_arrow_values_in_rtf_and_cf_html() {
        let summary = summarize(SCREENSHOT_TABLE_WITH_HEADER).unwrap();

        // RTF: 명시적 검정(\cf1)과 빨강(\cf2)을 사용하고 화살표가 붙은 5개 수치 뒤마다 즉시 \cf1 으로 복귀한다.
        assert!(summary.rtf.contains(r"\colortbl ;\red0\green0\blue0;\red220\green38\blue38;"));
        assert!(summary.rtf.contains(r"\cf2 13860\u8593?\cf1 "));
        assert!(summary.rtf.contains(r"\cf2 372k\u8593?\cf1 "));
        assert!(summary.rtf.contains(r"\cf2 72.2%\u8593?\cf1 "));
        assert!(summary.rtf.contains(r"\cf2 3.4\u8595?\cf1 "));
        assert!(summary.rtf.contains(r"\cf2 0.91\u8593?\cf1 "));
        assert_eq!(summary.rtf.matches(r"\cf2 ").count(), 5);
        assert!(summary.rtf.ends_with(r"\cf1 }"));
        assert!(!summary.rtf.contains(r"\cf2 11.2"));
        assert!(!summary.rtf.contains(r"\cf2 139"));
        assert!(!summary.rtf.contains(r"\cf2 nitrite"));

        // HTML: 화살표가 붙은 5개 수치만 빨간색 span, 나머지는 명시적 검정 span으로 감싸진다.
        assert!(summary.html.contains("<div style=\"color:#000000;\">"));
        assert!(summary.html.contains("<span style=\"color:#dc2626;\">13860↑</span>"));
        assert!(summary.html.contains("<span style=\"color:#dc2626;\">372k↑</span>"));
        assert!(summary.html.contains("<span style=\"color:#dc2626;\">72.2%↑</span>"));
        assert!(summary.html.contains("<span style=\"color:#dc2626;\">3.4↓</span>"));
        assert!(summary.html.contains("<span style=\"color:#dc2626;\">0.91↑</span>"));
        assert_eq!(summary.html.matches("<span style=\"color:#dc2626;\">").count(), 5);
        assert!(
            summary
                .html
                .contains("3.4↓</span><span style=\"color:#000000;\">, tChol = 112")
        );

        // CF_HTML 바이트 오프셋 검증
        let parse_offset = |key: &str| -> usize {
            summary
                .html
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        };
        let start_html = parse_offset("StartHTML:");
        let end_html = parse_offset("EndHTML:");
        let start_frag = parse_offset("StartFragment:");
        let end_frag = parse_offset("EndFragment:");

        assert_eq!(&summary.html[start_html..start_html + 6], "<html>");
        assert_eq!(end_html, summary.html.len());
        assert_eq!(
            &summary.html[start_frag - "<!--StartFragment-->".len()..start_frag],
            "<!--StartFragment-->"
        );
        assert_eq!(
            &summary.html[end_frag..end_frag + "<!--EndFragment-->".len()],
            "<!--EndFragment-->"
        );

        // 요청 시 실제 Windows RichTextBox 검증용 RTF 파일 출력.
        if let Some(path) = std::env::var_os("BELLSNAP_RTF_VERIFY_PATH") {
            std::fs::write(path, &summary.rtf).unwrap();
        }
    }

    #[test]
    fn urine_cell_threshold_uses_five() {
        assert_eq!(format_urine_cell("RBC", "0"), None);
        assert_eq!(format_urine_cell("WBC", "0-0"), None);
        assert_eq!(format_urine_cell("RBC", "2-3"), Some("RBC 소수".to_string()));
        assert_eq!(format_urine_cell("WBC", "3-5"), Some("WBC 소수".to_string()));
        assert_eq!(format_urine_cell("WBC", "5-7"), Some("WBC 다수".to_string()));
        assert_eq!(format_urine_cell("RBC", "6-10"), Some("RBC 다수".to_string()));
        assert_eq!(format_urine_cell("WBC", ">5"), Some("WBC 다수".to_string()));
        assert_eq!(format_urine_cell("WBC", "Many"), Some("WBC 다수".to_string()));
    }
}
