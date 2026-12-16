export type Role = 'admin' | 'hr' | 'manager';

export interface UserProfile {
  id: string;
  username: string;
  full_name: string;
  role: Role;
  managed_department_id?: string | null;
  is_active: boolean;
}

export interface NotificationItem {
  id: string;
  title: string;
  message: string;
  level: 'info' | 'success' | 'warning' | 'error';
  category: string;
  is_read: boolean;
  created_at: string;
}

export interface SystemLogItem {
  id: number;
  category: string;
  level: string;
  actor_user_id?: string | null;
  ip_address?: string | null;
  device_id?: string | null;
  message: string;
  created_at: string;
}

export interface SystemSettings {
  company_name: string;
  company_address: string;
  company_tax_code: string;
  company_phone: string;
  theme_mode: string;
  theme_color: string;
  language: string;
  timezone: string;
  closing_day: number;
  log_retention_days: number;
  ot_rate_normal?: number;
  ot_rate_weekend?: number;
  ot_rate_holiday?: number;
  ot_min_minutes?: number;
  ot_round_minutes?: number;
  ot_deduct_threshold?: boolean;
  ot_max_daily_minutes?: number;
  ot_calc_mode?: 'over_required_hours' | 'after_shift_end' | string;
}

export interface BlockedIpItem {
  ip: string;
  reason: string;
  blocked_at: string;
  blocked_until: string;
  remaining_minutes: number;
}

export interface RecentIpItem {
  ip: string;
  last_seen_at: string;
  request_count: number;
  is_blocked: boolean;
  last_path: string;
}

export interface SecurityIpsResponse {
  blocked: BlockedIpItem[];
  recent: RecentIpItem[];
}

const TOKEN_KEY = 'cc_access_token';
const REFRESH_KEY = 'cc_refresh_token';
const USER_KEY = 'cc_user';

export function getAccessToken(): string | null {
  return localStorage.getItem(TOKEN_KEY);
}

export function getSavedUser(): UserProfile | null {
  const token = getAccessToken();
  const raw = localStorage.getItem(USER_KEY);
  if (!token || !raw) return null;
  try {
    return JSON.parse(raw) as UserProfile;
  } catch {
    return null;
  }
}

export function saveAuthSession(accessToken: string, refreshToken: string, user: UserProfile) {
  localStorage.setItem(TOKEN_KEY, accessToken);
  localStorage.setItem(REFRESH_KEY, refreshToken);
  localStorage.setItem(USER_KEY, JSON.stringify(user));
  window.dispatchEvent(new CustomEvent('cc:token-refreshed'));
}

export function clearAuthSession() {
  localStorage.removeItem(TOKEN_KEY);
  localStorage.removeItem(REFRESH_KEY);
  localStorage.removeItem(USER_KEY);
}

async function tryRefreshToken(): Promise<boolean> {
  const refreshToken = localStorage.getItem(REFRESH_KEY);
  if (!refreshToken) return false;
  try {
    const resp = await fetch('/api/v1/auth/refresh', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ refresh_token: refreshToken }),
    });
    const json = await resp.json().catch(() => null);
    if (resp.ok && json?.success && json?.data?.access_token) {
      saveAuthSession(json.data.access_token, json.data.refresh_token, json.data.user);
      return true;
    }
  } catch {
    // ignore
  }
  return false;
}

export async function apiFetch<T>(path: string, options: RequestInit = {}, retry = true): Promise<T> {
  const token = getAccessToken();
  const headers = new Headers(options.headers || {});
  if (!headers.has('Content-Type') && options.body) {
    headers.set('Content-Type', 'application/json');
  }
  if (token) {
    headers.set('Authorization', `Bearer ${token}`);
  }

  const resp = await fetch(`/api/v1${path}`, { ...options, headers });
  if (resp.status === 401 && path !== '/auth/login' && path !== '/auth/refresh') {
    if (retry && (await tryRefreshToken())) {
      return apiFetch<T>(path, options, false);
    }
    clearAuthSession();
    window.dispatchEvent(new CustomEvent('cc:unauthorized'));
    throw new Error('Phiên đăng nhập đã hết hạn, vui lòng đăng nhập lại');
  }

  const json = await resp.json().catch(() => ({ success: false, error: { message: 'Lỗi phản hồi máy chủ' } }));

  if (!resp.ok || !json.success) {
    throw new Error(json?.error?.message || `Lỗi HTTP ${resp.status}`);
  }
  return json.data as T;
}

export interface PaginationMeta {
  page: number;
  limit: number;
  total: number;
}

export async function apiFetchPaginated<T>(
  path: string,
  options: RequestInit = {},
  retry = true
): Promise<{ data: T; meta: PaginationMeta }> {
  const token = getAccessToken();
  const headers = new Headers(options.headers || {});
  if (!headers.has('Content-Type') && options.body) {
    headers.set('Content-Type', 'application/json');
  }
  if (token) {
    headers.set('Authorization', `Bearer ${token}`);
  }

  const resp = await fetch(`/api/v1${path}`, { ...options, headers });
  if (resp.status === 401 && path !== '/auth/login' && path !== '/auth/refresh') {
    if (retry && (await tryRefreshToken())) {
      return apiFetchPaginated<T>(path, options, false);
    }
    clearAuthSession();
    window.dispatchEvent(new CustomEvent('cc:unauthorized'));
    throw new Error('Phiên đăng nhập đã hết hạn, vui lòng đăng nhập lại');
  }

  const json = await resp.json().catch(() => ({ success: false, error: { message: 'Lỗi phản hồi máy chủ' } }));
  if (!resp.ok || !json.success) {
    throw new Error(json?.error?.message || `Lỗi HTTP ${resp.status}`);
  }
  return {
    data: json.data as T,
    meta: (json.meta as PaginationMeta) || { page: 1, limit: 50, total: Array.isArray(json.data) ? json.data.length : 0 },
  };
}
