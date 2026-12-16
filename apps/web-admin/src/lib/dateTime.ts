/**
 * Chuẩn hóa chuỗi thời gian UTC từ SQLite (`YYYY-MM-DD HH:MM:SS`) hoặc RFC3339 (`+00:00` / `Z`)
 * sang đối tượng `Date` theo múi giờ cục bộ (GMT+7 trên máy người dùng VN).
 */
export function parseServerDate(raw?: string | null): Date | null {
  if (!raw) return null;
  let s = raw.trim();
  if (!s) return null;

  s = s.replace(/^(\d{4}-\d{2}-\d{2})\s+/, '$1T');
  // Chuẩn hóa phần thập phân > 3 chữ số (nanosecond từ Rust) về millisecond để tương thích mọi WebView
  s = s.replace(/\.(\d{3})\d+/, '.$1');
  if (!/(Z|[+-]\d{2}:?\d{2})$/i.test(s)) {
    s += 'Z';
  }

  const d = new Date(s);
  return Number.isNaN(d.getTime()) ? null : d;
}

export function formatDateTimeVN(raw?: string | null, fallback = '—'): string {
  if (!raw) return fallback;
  const d = parseServerDate(raw);
  if (!d) return raw;
  return d.toLocaleString('vi-VN', { hour12: false });
}

export function formatTimeVN(raw?: string | null, fallback = ''): string {
  if (!raw) return fallback;
  const d = parseServerDate(raw);
  if (!d) return raw.slice(11, 19) || raw;
  return d.toLocaleTimeString('vi-VN', { hour12: false });
}
