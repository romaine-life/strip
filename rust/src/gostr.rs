//! The few pieces of Go's fmt, strings, strconv, path/filepath, net/url and sort the strip's
//! words depend on, worked as Go works them. The shared crates hold JSON (gojson), time
//! (gotime), strings, case and %q (gostrings) and paths (gopath); the rest here have no
//! crate of their own yet.

/// Go's `%.Nf` of a float64: Rust rounds as Go does, but writes the infinities and NaN
/// otherwise.
pub(crate) fn fixed(v: f64, prec: usize) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "+Inf" } else { "-Inf" }.into();
    }
    format!("{v:.prec$}")
}

/// Go's `int(f)` on amd64: toward zero, and the most negative int for what doesn't fit.
pub(crate) fn int(f: f64) -> i64 {
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    if f.is_nan() || f >= TWO_63 || f < -TWO_63 {
        return i64::MIN;
    }
    f as i64
}

/// Go's `strings.Fields` joined by single spaces.
pub(crate) fn flat(s: &str) -> String {
    gostrings::strings::fields(s).join(" ")
}

/// Go's `strings.NewReplacer(old1, new1, ...).Replace(s)` for olds none of which is a
/// prefix of another: each place in s takes the first old that matches there, and what
/// replaced it is never read again.
pub(crate) fn replace_each(s: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    'next: while i < s.len() {
        for (old, new) in pairs {
            if !old.is_empty() && s[i..].starts_with(old) {
                out.push_str(new);
                i += old.len();
                continue 'next;
            }
        }
        let c = s[i..].chars().next().unwrap_or_default();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// Go's `filepath.Base`, on this PC's separators and volume names.
pub(crate) fn file_base(path: &str) -> String {
    gopath::base(path)
}

/// Go's `string(r[:n-1]) + "…"` over a string's runes, when it has more than n.
pub(crate) fn limit(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub(crate) use gostrings::strconv::quote;
pub(crate) use gostrings::strings::{equal_fold, to_lower, to_upper};

/// Go's `url.QueryEscape`.
pub(crate) fn query_escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Go's `url.Values.Encode`: keys sorted, each value escaped.
pub(crate) fn encode_query(values: &[(&str, &str)]) -> String {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    sorted
        .iter()
        .map(|(k, v)| format!("{}={}", query_escape(k), query_escape(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Go's `strings.LastIndexAny(s, chars)`, by byte offset.
pub(crate) fn last_index_any(s: &str, chars: &str) -> Option<usize> {
    s.char_indices()
        .rev()
        .find(|(_, c)| chars.contains(*c))
        .map(|(i, _)| i)
}

/// Go's stable sort (`sort.SliceStable`, `slices.SortStableFunc`): insertion sort over
/// blocks of 20, then SymMerge, so a comparison that isn't a total order still sorts as
/// Go's does, where Rust's own sort may panic.
pub(crate) fn sort_stable<T>(data: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
    let n = data.len();
    let mut block = 20;
    let (mut a, mut b) = (0, block);
    while b <= n {
        insertion_sort(data, a, b, &mut less);
        a = b;
        b += block;
    }
    insertion_sort(data, a, n, &mut less);
    while block < n {
        a = 0;
        b = 2 * block;
        while b <= n {
            sym_merge(data, a, a + block, b, &mut less);
            a = b;
            b += 2 * block;
        }
        let m = a + block;
        if m < n {
            sym_merge(data, a, m, n, &mut less);
        }
        block *= 2;
    }
}

fn insertion_sort<T>(data: &mut [T], a: usize, b: usize, less: &mut impl FnMut(&T, &T) -> bool) {
    for i in a + 1..b {
        let mut j = i;
        while j > a && less(&data[j], &data[j - 1]) {
            data.swap(j, j - 1);
            j -= 1;
        }
    }
}

fn sym_merge<T>(
    data: &mut [T],
    a: usize,
    m: usize,
    b: usize,
    less: &mut impl FnMut(&T, &T) -> bool,
) {
    if m - a == 1 {
        let (mut i, mut j) = (m, b);
        while i < j {
            let h = (i + j) / 2;
            if less(&data[h], &data[a]) {
                i = h + 1;
            } else {
                j = h;
            }
        }
        for k in a..i.saturating_sub(1) {
            data.swap(k, k + 1);
        }
        return;
    }
    if b - m == 1 {
        let (mut i, mut j) = (a, m);
        while i < j {
            let h = (i + j) / 2;
            if !less(&data[m], &data[h]) {
                i = h + 1;
            } else {
                j = h;
            }
        }
        let mut k = m;
        while k > i {
            data.swap(k, k - 1);
            k -= 1;
        }
        return;
    }
    let mid = (a + b) / 2;
    let n = mid + m;
    let (mut start, mut r) = if m > mid { (n - b, mid) } else { (a, m) };
    let p = n - 1;
    while start < r {
        let c = (start + r) / 2;
        if !less(&data[p - c], &data[c]) {
            start = c + 1;
        } else {
            r = c;
        }
    }
    let end = n - start;
    if start < m && m < end {
        rotate(data, start, m, end);
    }
    if a < start && start < mid {
        sym_merge(data, a, start, mid, less);
    }
    if mid < end && end < b {
        sym_merge(data, mid, end, b, less);
    }
}

fn rotate<T>(data: &mut [T], a: usize, m: usize, b: usize) {
    let (mut i, mut j) = (m - a, b - m);
    while i != j {
        if i > j {
            swap_range(data, m - i, m, j);
            i -= j;
        } else {
            swap_range(data, m - i, m + j - i, i);
            j -= i;
        }
    }
    swap_range(data, m - i, m, i);
}

fn swap_range<T>(data: &mut [T], a: usize, b: usize, n: usize) {
    for i in 0..n {
        data.swap(a + i, b + i);
    }
}
