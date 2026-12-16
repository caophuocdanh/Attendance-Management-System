import React, { useCallback, useEffect, useState } from 'react';
import { Ban, CheckCircle2, KeyRound, Plus, RefreshCw, Save, ScrollText, Settings, Shield, ShieldAlert, Users, Wifi } from 'lucide-react';
import { apiFetch, apiFetchPaginated, SecurityIpsResponse, SystemLogItem, SystemSettings, UserProfile } from '../../lib/api';
import { formatDateTimeVN } from '../../lib/dateTime';
import { useSse } from '../../app/SseProvider';
import { useToast } from '../../app/ToastProvider';
import { DepartmentItem } from '../departments/DepartmentsPage';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';

export const SettingsPage: React.FC<{ user: UserProfile; onCompanyUpdated?: (name: string) => void }> = ({
  user,
  onCompanyUpdated,
}) => {
  const { pushToast } = useToast();
  const { connected, errorLogs } = useSse();
  const [tab, setTab] = useState<'general' | 'users' | 'logs' | 'security'>('general');

  // General settings
  const [settings, setSettings] = useState<SystemSettings | null>(null);
  const [savingSettings, setSavingSettings] = useState(false);

  // Users
  const [users, setUsers] = useState<UserProfile[]>([]);
  const [departments, setDepartments] = useState<DepartmentItem[]>([]);
  const [createOpen, setCreateOpen] = useState(false);
  const [uUsername, setUUsername] = useState('');
  const [uPassword, setUPassword] = useState('');
  const [uFullName, setUFullName] = useState('');
  const [uRole, setURole] = useState<'admin' | 'hr' | 'manager'>('hr');
  const [uDeptId, setUDeptId] = useState('');

  const [resetUserId, setResetUserId] = useState<string | null>(null);
  const [resetPw, setResetPw] = useState('');

  // System logs
  const [logs, setLogs] = useState<SystemLogItem[]>([]);
  const [logCategory, setLogCategory] = useState('');
  const [logLevel, setLogLevel] = useState('');
  const [logPage, setLogPage] = useState(1);
  const [logTotal, setLogTotal] = useState(0);
  const [loadingLogs, setLoadingLogs] = useState(false);

  // Security & IP Blocklist
  const [securityData, setSecurityData] = useState<SecurityIpsResponse | null>(null);
  const [loadingSecurity, setLoadingSecurity] = useState(false);
  const [blockIpInput, setBlockIpInput] = useState('');
  const [blockReasonInput, setBlockReasonInput] = useState('Chặn thủ công bởi Admin');
  const [blockMinutesInput, setBlockMinutesInput] = useState(30);

  const usersSort = useTableSort(users, {
    username: (u) => u.username,
    full_name: (u) => u.full_name,
    role: (u) => u.role,
    department: (u) => departments.find((d) => d.id === u.managed_department_id)?.name || '',
    is_active: (u) => (u.is_active ? 1 : 0),
  });

  const logsSort = useTableSort(logs, {
    created_at: (l) => l.created_at,
    ip_address: (l) => l.ip_address || '',
    category: (l) => l.category,
    level: (l) => l.level,
    message: (l) => l.message,
  });

  const blockedIpSort = useTableSort(securityData?.blocked ?? [], {
    ip: (b) => b.ip,
    reason: (b) => b.reason,
    blocked_at: (b) => b.blocked_at,
    remaining_minutes: (b) => b.remaining_minutes,
    blocked_until: (b) => b.blocked_until,
  });

  const recentIpSort = useTableSort(securityData?.recent ?? [], {
    ip: (r) => r.ip,
    last_seen_at: (r) => r.last_seen_at,
    request_count: (r) => r.request_count,
    last_path: (r) => r.last_path,
    is_blocked: (r) => (r.is_blocked ? 1 : 0),
  });

  const loadSettings = useCallback(async () => {
    try {
      const s = await apiFetch<SystemSettings>('/settings');
      setSettings(s);
    } catch (err) {
      pushToast('Không tải được cài đặt', 'error', err instanceof Error ? err.message : String(err));
    }
  }, [pushToast]);

  const canManageUsers = user.role === 'admin' || user.role === 'manager';

  const loadUsers = useCallback(async () => {
    if (!canManageUsers) return;
    try {
      const [uList, dList] = await Promise.all([
        apiFetch<UserProfile[]>('/users'),
        apiFetch<DepartmentItem[]>('/departments'),
      ]);
      setUsers(uList);
      setDepartments(dList);
    } catch (err) {
      pushToast('Không tải được danh sách tài khoản', 'error', err instanceof Error ? err.message : String(err));
    }
  }, [canManageUsers, pushToast]);

  const loadLogs = useCallback(async () => {
    setLoadingLogs(true);
    try {
      const qs = new URLSearchParams();
      if (logCategory) qs.set('category', logCategory);
      if (logLevel) qs.set('level', logLevel);
      qs.set('page', String(logPage));
      qs.set('limit', '50');
      const res = await apiFetchPaginated<SystemLogItem[]>(`/logs?${qs}`);
      setLogs(res.data);
      setLogTotal(res.meta.total);
    } catch (err) {
      pushToast('Không tải được nhật ký', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setLoadingLogs(false);
    }
  }, [logCategory, logLevel, logPage, pushToast]);

  const loadSecurity = useCallback(async () => {
    if (user.role !== 'admin') return;
    setLoadingSecurity(true);
    try {
      const res = await apiFetch<SecurityIpsResponse>('/security/ips');
      setSecurityData(res);
    } catch (err) {
      pushToast('Không tải được danh sách IP bảo mật', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setLoadingSecurity(false);
    }
  }, [canManageUsers, pushToast]);

  useEffect(() => {
    loadSettings();
  }, [loadSettings]);

  useEffect(() => {
    if (tab === 'users') loadUsers();
    if (tab === 'logs') loadLogs();
    if (tab === 'security') loadSecurity();
  }, [tab, loadUsers, loadLogs, loadSecurity]);

  useEffect(() => {
    if (tab === 'logs' && logPage === 1 && errorLogs.length > 0) {
      loadLogs();
    }
    if (tab === 'security' && errorLogs.length > 0) {
      loadSecurity();
    }
  }, [errorLogs.length, tab, logPage, loadLogs, loadSecurity]);

  const handleSaveSettings = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!settings) return;
    setSavingSettings(true);
    try {
      await apiFetch('/settings', {
        method: 'PUT',
        body: JSON.stringify(settings),
      });
      onCompanyUpdated?.(settings.company_name);
      pushToast('Đã lưu cài đặt hệ thống', 'success');
    } catch (err) {
      pushToast('Lưu cài đặt thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setSavingSettings(false);
    }
  };

  const handleCreateUser = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await apiFetch('/users', {
        method: 'POST',
        body: JSON.stringify({
          username: uUsername.trim(),
          password: uPassword,
          full_name: uFullName.trim(),
          role: uRole,
          managed_department_id: uRole === 'manager' && uDeptId ? uDeptId : null,
        }),
      });
      pushToast('Đã tạo tài khoản mới', 'success');
      setCreateOpen(false);
      setUUsername('');
      setUPassword('');
      setUFullName('');
      await loadUsers();
    } catch (err) {
      pushToast('Tạo tài khoản thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleToggleUserActive = async (u: UserProfile) => {
    try {
      await apiFetch(`/users/${u.id}`, {
        method: 'PUT',
        body: JSON.stringify({
          full_name: u.full_name,
          role: u.role,
          managed_department_id: u.managed_department_id || null,
          is_active: !u.is_active,
        }),
      });
      pushToast(`Đã ${!u.is_active ? 'kích hoạt' : 'khóa'} tài khoản ${u.username}`, 'success');
      await loadUsers();
    } catch (err) {
      pushToast('Cập nhật thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleResetPassword = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!resetUserId) return;
    try {
      await apiFetch(`/users/${resetUserId}/reset-password`, {
        method: 'POST',
        body: JSON.stringify({ new_password: resetPw }),
      });
      pushToast('Đã đặt lại mật khẩu', 'success');
      setResetUserId(null);
      setResetPw('');
    } catch (err) {
      pushToast('Đặt lại mật khẩu thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleBlockIp = async (ip: string, reason?: string, durationMinutes?: number) => {
    const cleanIp = ip.trim();
    if (!cleanIp) return;
    try {
      await apiFetch('/security/ips/block', {
        method: 'POST',
        body: JSON.stringify({
          ip: cleanIp,
          reason: (reason ?? blockReasonInput).trim() || 'Chặn thủ công bởi Admin',
          minutes: durationMinutes ?? blockMinutesInput,
        }),
      });
      pushToast(`Đã chặn IP ${cleanIp}`, 'success');
      setBlockIpInput('');
      await loadSecurity();
    } catch (err) {
      pushToast('Chặn IP thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleUnblockIp = async (ip: string) => {
    try {
      await apiFetch('/security/ips/unblock', {
        method: 'POST',
        body: JSON.stringify({ ip }),
      });
      pushToast(`Đã gỡ chặn IP ${ip}`, 'success');
      await loadSecurity();
    } catch (err) {
      pushToast('Gỡ chặn IP thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const totalLogPages = Math.max(1, Math.ceil(logTotal / 50));

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold flex items-center gap-2">
            <Settings className="h-5 w-5 text-accent" /> Cài đặt &amp; Nhật ký Hệ thống
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Cấu hình thông tin đơn vị, phân quyền tài khoản HR/Quản lý và tra cứu nhật ký hoạt động
          </p>
        </div>
      </div>

      <div className="flex flex-wrap gap-2 bg-white dark:bg-slate-900 p-2 rounded-xl border border-slate-200 dark:border-slate-800 text-xs">
        <button
          onClick={() => setTab('general')}
          className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg font-semibold ${
            tab === 'general' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          <Settings className="h-3.5 w-3.5" /> Cài đặt chung
        </button>
        {canManageUsers && (
          <button
            onClick={() => setTab('users')}
            className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg font-semibold ${
              tab === 'users' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
            }`}
          >
            <Users className="h-3.5 w-3.5" /> Tài khoản &amp; Phân quyền
          </button>
        )}
        <button
          onClick={() => setTab('logs')}
          className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg font-semibold ${
            tab === 'logs' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          <ScrollText className="h-3.5 w-3.5" /> Nhật ký hệ thống
        </button>
        {user.role === 'admin' && (
          <button
            onClick={() => setTab('security')}
            className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg font-semibold ${
              tab === 'security' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
            }`}
          >
            <ShieldAlert className="h-3.5 w-3.5" /> Bảo mật &amp; Chặn IP
          </button>
        )}
      </div>

      {tab === 'general' && settings && (
        <form onSubmit={handleSaveSettings} className="w-full space-y-4 text-xs">
          {/* Nhóm 1: Thông tin đơn vị / công ty */}
          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3">
            <div>
              <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">Thông tin đơn vị / công ty</h3>
              <p className="text-[11px] text-slate-500">Hiển thị trên giao diện quản trị và tiêu đề các báo cáo xuất ra.</p>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
              <div>
                <label className="block font-medium mb-1">Tên công ty / đơn vị *</label>
                <input
                  value={settings.company_name}
                  onChange={(e) => setSettings({ ...settings, company_name: e.target.value })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Mã số thuế</label>
                <input
                  value={settings.company_tax_code}
                  onChange={(e) => setSettings({ ...settings, company_tax_code: e.target.value })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Số điện thoại</label>
                <input
                  value={settings.company_phone}
                  onChange={(e) => setSettings({ ...settings, company_phone: e.target.value })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div className="sm:col-span-2 lg:col-span-3">
                <label className="block font-medium mb-1">Địa chỉ</label>
                <input
                  value={settings.company_address}
                  onChange={(e) => setSettings({ ...settings, company_address: e.target.value })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
            </div>
          </div>

          {/* Nhóm 2: Hệ thống & Kỳ công */}
          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3">
            <div>
              <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">Hệ thống &amp; Kỳ chốt công</h3>
              <p className="text-[11px] text-slate-500">Thiết lập múi giờ, chu kỳ chốt công hàng tháng và thời gian lưu nhật ký.</p>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <div>
                <label className="block font-medium mb-1">Múi giờ</label>
                <input
                  value={settings.timezone}
                  onChange={(e) => setSettings({ ...settings, timezone: e.target.value })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Ngày chốt công hàng tháng</label>
                <input
                  type="number"
                  min={1}
                  max={31}
                  value={settings.closing_day}
                  onChange={(e) => setSettings({ ...settings, closing_day: Number(e.target.value) || 25 })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Lưu trữ nhật ký (ngày)</label>
                <input
                  type="number"
                  min={7}
                  max={3650}
                  value={settings.log_retention_days}
                  onChange={(e) => setSettings({ ...settings, log_retention_days: Number(e.target.value) || 90 })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
            </div>
          </div>

          {/* Nhóm 3: Hệ số & Quy tắc Tăng ca (OT) */}
          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-4">
            <div>
              <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100">Hệ số &amp; Quy tắc tính Tăng ca (OT)</h3>
              <p className="text-[11px] text-slate-500">
                Áp dụng khi bấm &quot;Tính công theo Ca&quot; hoặc tự động tính công sau khi tải dữ liệu từ MCC.
              </p>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <div>
                <label className="block font-medium mb-1">Hệ số OT ngày thường</label>
                <input
                  type="number"
                  step="0.1"
                  min={1}
                  max={10}
                  value={settings.ot_rate_normal ?? 1.5}
                  onChange={(e) => setSettings({ ...settings, ot_rate_normal: Number(e.target.value) || 1.5 })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Hệ số OT cuối tuần</label>
                <input
                  type="number"
                  step="0.1"
                  min={1}
                  max={10}
                  value={settings.ot_rate_weekend ?? 2.0}
                  onChange={(e) => setSettings({ ...settings, ot_rate_weekend: Number(e.target.value) || 2.0 })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Hệ số OT ngày lễ</label>
                <input
                  type="number"
                  step="0.1"
                  min={1}
                  max={10}
                  value={settings.ot_rate_holiday ?? 3.0}
                  onChange={(e) => setSettings({ ...settings, ot_rate_holiday: Number(e.target.value) || 3.0 })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3 pt-2 border-t border-slate-100 dark:border-slate-800/80">
              <div>
                <label className="block font-medium mb-1">Ngưỡng bắt đầu tính OT (phút)</label>
                <input
                  type="number"
                  min={0}
                  max={240}
                  step={5}
                  value={settings.ot_min_minutes ?? 30}
                  onChange={(e) => setSettings({ ...settings, ot_min_minutes: Math.max(0, Number(e.target.value) || 0) })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
                <span className="text-[10px] text-slate-400">VD: 30 = làm thêm từ 30p mới tính OT</span>
              </div>
              <div>
                <label className="block font-medium mb-1">Cách tính thời gian OT</label>
                <select
                  value={settings.ot_calc_mode || 'over_required_hours'}
                  onChange={(e) => setSettings({ ...settings, ot_calc_mode: e.target.value })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  <option value="over_required_hours">Vượt giờ công chuẩn</option>
                  <option value="after_shift_end">Từ sau giờ tan ca</option>
                </select>
                <span className="text-[10px] text-slate-400">Sau giờ tan ca tránh cộng giờ đi sớm</span>
              </div>
              <div>
                <label className="block font-medium mb-1">Làm tròn OT (phút)</label>
                <select
                  value={settings.ot_round_minutes ?? 0}
                  onChange={(e) => setSettings({ ...settings, ot_round_minutes: Number(e.target.value) || 0 })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  <option value={0}>Không làm tròn (từng phút)</option>
                  <option value={15}>Làm tròn xuống 15 phút</option>
                  <option value={30}>Làm tròn xuống 30 phút</option>
                  <option value={60}>Làm tròn xuống 60 phút</option>
                </select>
              </div>
              <div>
                <label className="block font-medium mb-1">OT tối đa / ngày (phút)</label>
                <input
                  type="number"
                  min={0}
                  max={720}
                  step={30}
                  value={settings.ot_max_daily_minutes ?? 240}
                  onChange={(e) => setSettings({ ...settings, ot_max_daily_minutes: Math.max(0, Number(e.target.value) || 0) })}
                  disabled={user.role !== 'admin'}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
                <span className="text-[10px] text-slate-400">0 = Không giới hạn (VD: 240p = 4 giờ)</span>
              </div>
            </div>
            <label className="inline-flex items-center gap-2 text-xs text-slate-700 dark:text-slate-300 cursor-pointer">
              <input
                type="checkbox"
                checked={!!settings.ot_deduct_threshold}
                onChange={(e) => setSettings({ ...settings, ot_deduct_threshold: e.target.checked })}
                disabled={user.role !== 'admin'}
              />
              <span>Chỉ tính phần vượt quá ngưỡng (VD: ngưỡng 30p, làm thêm 45p → tính 15p OT)</span>
            </label>
          </div>

          {user.role === 'admin' ? (
            <button
              type="submit"
              disabled={savingSettings}
              className="inline-flex items-center gap-1.5 px-4 py-1.5 rounded-lg bg-accent text-white font-semibold hover:opacity-95 disabled:opacity-60"
            >
              <Save className="h-3.5 w-3.5" /> {savingSettings ? 'Đang lưu...' : 'Lưu cài đặt'}
            </button>
          ) : (
            <p className="text-[11px] text-amber-600">Chỉ Admin mới có quyền chỉnh sửa cài đặt hệ thống.</p>
          )}
        </form>
      )}

      {tab === 'users' && canManageUsers && (
        <div className="space-y-3 text-xs">
          <div className="flex justify-end">
            <button
              onClick={() => setCreateOpen(true)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent text-white font-semibold"
            >
              <Plus className="h-3.5 w-3.5" /> Thêm tài khoản
            </button>
          </div>
          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
            <table className="w-full text-left border-collapse">
              <thead>
                <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                  <th className="p-3 w-12 text-center">STT</th>
                  <SortableTh label="Tên đăng nhập" sortKey="username" sortState={usersSort.sortState} onSort={usersSort.toggleSort} />
                  <SortableTh label="Họ tên" sortKey="full_name" sortState={usersSort.sortState} onSort={usersSort.toggleSort} />
                  <SortableTh label="Vai trò" sortKey="role" sortState={usersSort.sortState} onSort={usersSort.toggleSort} />
                  <SortableTh label="Phòng ban quản lý" sortKey="department" sortState={usersSort.sortState} onSort={usersSort.toggleSort} />
                  <SortableTh label="Trạng thái" sortKey="is_active" sortState={usersSort.sortState} onSort={usersSort.toggleSort} />
                  <th className="p-3 text-right">Thao tác</th>
                </tr>
              </thead>
              <tbody>
                {usersSort.sortedRows.map((u, idx) => {
                  const deptName = departments.find((d) => d.id === u.managed_department_id)?.name;
                  return (
                    <tr key={u.id} className="border-b border-slate-100 dark:border-slate-800/70">
                      <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                      <td className="p-3 font-mono font-bold">{u.username}</td>
                      <td className="p-3">{u.full_name}</td>
                      <td className="p-3">
                        <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-slate-100 dark:bg-slate-800 uppercase font-semibold text-[11px]">
                          <Shield className="h-3 w-3 text-accent" /> {u.role}
                        </span>
                      </td>
                      <td className="p-3">{deptName || 'Toàn công ty'}</td>
                      <td className="p-3">
                        <span
                          className={`px-2 py-0.5 rounded-full text-[11px] font-medium ${
                            u.is_active
                              ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-300'
                              : 'bg-rose-100 text-rose-700 dark:bg-rose-950/60 dark:text-rose-300'
                          }`}
                        >
                          {u.is_active ? 'Hoạt động' : 'Đã khóa'}
                        </span>
                      </td>
                      <td className="p-3 text-right space-x-1.5">
                        {(user.role === 'admin' || u.id === user.id || u.role === 'hr') && (
                          <button
                            onClick={() => {
                              setResetUserId(u.id);
                              setResetPw('');
                            }}
                            className="inline-flex items-center gap-1 px-2 py-1 rounded border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
                          >
                            <KeyRound className="h-3 w-3" /> Đổi MK
                          </button>
                        )}
                        {u.username !== 'admin' && (user.role === 'admin' || u.role === 'hr') && (
                          <button
                            onClick={() => handleToggleUserActive(u)}
                            className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
                          >
                            {u.is_active ? 'Khóa' : 'Mở khóa'}
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {tab === 'logs' && (
        <div className="space-y-3 text-xs">
          <div className="flex flex-wrap items-center gap-2 bg-white dark:bg-slate-900 p-3 rounded-xl border border-slate-200 dark:border-slate-800">
            <select
              value={logCategory}
              onChange={(e) => {
                setLogCategory(e.target.value);
                setLogPage(1);
              }}
              className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
            >
              <option value="">Tất cả phân loại</option>
              <option value="attendance">Chấm công &amp; MCC</option>
              <option value="device_error">Lỗi thiết bị</option>
              <option value="system">Hệ thống &amp; Tự động</option>
              <option value="login">Đăng nhập</option>
              <option value="config">Cấu hình</option>
              <option value="ddos">DDoS / Chặn IP</option>
            </select>
            <select
              value={logLevel}
              onChange={(e) => {
                setLogLevel(e.target.value);
                setLogPage(1);
              }}
              className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
            >
              <option value="">Tất cả mức độ</option>
              <option value="info">Info</option>
              <option value="warn">Cảnh báo (Warn)</option>
              <option value="error">Lỗi (Error)</option>
            </select>
            <button
              onClick={loadLogs}
              className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loadingLogs ? 'animate-spin' : ''}`} /> Làm mới
            </button>
            <span
              className={`ml-auto inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[11px] font-medium ${
                connected
                  ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-300'
                  : 'bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400'
              }`}
            >
              <Wifi className="h-3 w-3" /> {connected ? 'SSE Realtime đang bật' : 'Mất kết nối SSE'}
            </span>
          </div>

          {errorLogs.length > 0 && (
            <div className="bg-amber-50/70 dark:bg-amber-950/20 border border-amber-200 dark:border-amber-900/60 rounded-xl p-3 space-y-1.5">
              <div className="font-semibold text-amber-800 dark:text-amber-300 flex items-center gap-1.5">
                <ShieldAlert className="h-3.5 w-3.5" /> Sự kiện bảo mật &amp; lỗi Realtime (SSE mới nhất)
              </div>
              <div className="max-h-28 overflow-y-auto space-y-1 font-mono text-[11px]">
                {errorLogs.slice(0, 5).map((e, idx) => (
                  <div key={`${e.time}-${idx}`} className="flex items-center gap-2 text-slate-700 dark:text-slate-300">
                    <span className="text-slate-400 shrink-0">{formatDateTimeVN(e.time)}</span>
                    <span className="px-1.5 py-0.5 rounded bg-amber-100 dark:bg-amber-900/60 text-amber-800 dark:text-amber-200 uppercase text-[10px]">
                      {e.category}
                    </span>
                    <span className="truncate">{e.message}</span>
                  </div>
                ))}
              </div>
            </div>
          )}

          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
            <table className="w-full text-left border-collapse">
              <thead>
                <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                  <th className="p-3 w-12 text-center">STT</th>
                  <SortableTh label="Thời gian" sortKey="created_at" sortState={logsSort.sortState} onSort={logsSort.toggleSort} />
                  <SortableTh label="Địa chỉ IP" sortKey="ip_address" sortState={logsSort.sortState} onSort={logsSort.toggleSort} />
                  <SortableTh label="Phân loại" sortKey="category" sortState={logsSort.sortState} onSort={logsSort.toggleSort} />
                  <SortableTh label="Mức" sortKey="level" sortState={logsSort.sortState} onSort={logsSort.toggleSort} />
                  <SortableTh label="Nội dung" sortKey="message" sortState={logsSort.sortState} onSort={logsSort.toggleSort} />
                </tr>
              </thead>
              <tbody>
                {logs.length === 0 ? (
                  <tr><td colSpan={6} className="p-6 text-center text-slate-400">Không có nhật ký nào.</td></tr>
                ) : (
                  logsSort.sortedRows.map((l, idx) => (
                    <tr key={l.id} className="border-b border-slate-100 dark:border-slate-800/70">
                      <td className="p-3 text-center font-mono text-slate-400">{(logPage - 1) * 50 + idx + 1}</td>
                      <td className="p-3 font-mono whitespace-nowrap">{formatDateTimeVN(l.created_at)}</td>
                      <td className="p-3 font-mono text-slate-600 dark:text-slate-300 whitespace-nowrap">{l.ip_address || '—'}</td>
                      <td className="p-3 font-mono">{l.category}</td>
                      <td className="p-3">
                        <span
                          className={`px-2 py-0.5 rounded text-[10px] font-bold uppercase ${
                            l.level === 'error'
                              ? 'bg-rose-100 text-rose-700'
                              : l.level === 'warn'
                              ? 'bg-amber-100 text-amber-700'
                              : 'bg-slate-100 text-slate-700 dark:bg-slate-800 dark:text-slate-300'
                          }`}
                        >
                          {l.level}
                        </span>
                      </td>
                      <td className="p-3">{l.message}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          <div className="flex items-center justify-between text-slate-500">
            <span>Tổng {logTotal} bản ghi · Trang {logPage} / {totalLogPages}</span>
            <div className="flex gap-2">
              <button
                disabled={logPage <= 1}
                onClick={() => setLogPage((p) => Math.max(1, p - 1))}
                className="px-2.5 py-1 rounded border border-slate-300 dark:border-slate-700 disabled:opacity-40"
              >
                Trang trước
              </button>
              <button
                disabled={logPage >= totalLogPages}
                onClick={() => setLogPage((p) => p + 1)}
                className="px-2.5 py-1 rounded border border-slate-300 dark:border-slate-700 disabled:opacity-40"
              >
                Trang sau
              </button>
            </div>
          </div>
        </div>
      )}

      {tab === 'security' && user.role === 'admin' && (
        <div className="space-y-4 text-xs">
          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h3 className="font-bold text-sm flex items-center gap-1.5">
                  <ShieldAlert className="h-4 w-4 text-rose-500" /> Chống DDoS &amp; Giới hạn Đăng nhập
                </h3>
                <p className="text-slate-500 dark:text-slate-400 text-[11px]">
                  Hệ thống tự động khóa IP 30 phút nếu đăng nhập sai 5 lần liên tiếp hoặc spam vượt ngưỡng 5 lần trong 10 giây.
                </p>
              </div>
              <button
                onClick={loadSecurity}
                className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loadingSecurity ? 'animate-spin' : ''}`} /> Làm mới
              </button>
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                handleBlockIp(blockIpInput);
              }}
              className="flex flex-wrap items-end gap-2 pt-2 border-t border-slate-100 dark:border-slate-800"
            >
              <div>
                <label className="block font-medium mb-1">Địa chỉ IP cần chặn</label>
                <input
                  value={blockIpInput}
                  onChange={(e) => setBlockIpInput(e.target.value)}
                  placeholder="VD: 192.168.1.55"
                  required
                  className="px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono w-44"
                />
              </div>
              <div className="flex-1 min-w-[180px]">
                <label className="block font-medium mb-1">Lý do chặn</label>
                <input
                  value={blockReasonInput}
                  onChange={(e) => setBlockReasonInput(e.target.value)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Thời hạn (phút)</label>
                <input
                  type="number"
                  min={1}
                  max={525600}
                  value={blockMinutesInput}
                  onChange={(e) => setBlockMinutesInput(Number(e.target.value) || 30)}
                  className="px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono w-24"
                />
              </div>
              <button
                type="submit"
                className="inline-flex items-center gap-1 px-3 py-1.5 rounded-lg bg-rose-600 text-white font-semibold hover:bg-rose-700"
              >
                <Ban className="h-3.5 w-3.5" /> Chặn IP
              </button>
            </form>
          </div>

          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
            <div className="p-3 border-b border-slate-200 dark:border-slate-800 font-bold flex items-center justify-between">
              <span>Danh sách IP đang bị chặn ({securityData?.blocked.length ?? 0})</span>
            </div>
            <table className="w-full text-left border-collapse">
              <thead>
                <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                  <th className="p-3 w-12 text-center">STT</th>
                  <SortableTh label="Địa chỉ IP" sortKey="ip" sortState={blockedIpSort.sortState} onSort={blockedIpSort.toggleSort} />
                  <SortableTh label="Lý do" sortKey="reason" sortState={blockedIpSort.sortState} onSort={blockedIpSort.toggleSort} />
                  <SortableTh label="Khóa lúc" sortKey="blocked_at" sortState={blockedIpSort.sortState} onSort={blockedIpSort.toggleSort} />
                  <SortableTh label="Còn lại" sortKey="remaining_minutes" sortState={blockedIpSort.sortState} onSort={blockedIpSort.toggleSort} />
                  <SortableTh label="Hết hạn lúc" sortKey="blocked_until" sortState={blockedIpSort.sortState} onSort={blockedIpSort.toggleSort} />
                  <th className="p-3 text-right">Thao tác</th>
                </tr>
              </thead>
              <tbody>
                {!securityData || securityData.blocked.length === 0 ? (
                  <tr><td colSpan={7} className="p-6 text-center text-slate-400">Hiện không có IP nào bị chặn.</td></tr>
                ) : (
                  blockedIpSort.sortedRows.map((b, idx) => (
                    <tr key={b.ip} className="border-b border-slate-100 dark:border-slate-800/70">
                      <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                      <td className="p-3 font-mono font-bold text-rose-600">{b.ip}</td>
                      <td className="p-3">{b.reason}</td>
                      <td className="p-3 font-mono">{formatDateTimeVN(b.blocked_at)}</td>
                      <td className="p-3 font-mono">{b.remaining_minutes} phút</td>
                      <td className="p-3 font-mono">{formatDateTimeVN(b.blocked_until)}</td>
                      <td className="p-3 text-right">
                        <button
                          onClick={() => handleUnblockIp(b.ip)}
                          className="inline-flex items-center gap-1 px-2.5 py-1 rounded border border-emerald-300 text-emerald-700 hover:bg-emerald-50 dark:border-emerald-800 dark:text-emerald-300"
                        >
                          <CheckCircle2 className="h-3 w-3" /> Gỡ chặn
                        </button>
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
            <div className="p-3 border-b border-slate-200 dark:border-slate-800 font-bold">
              IP truy cập gần đây (Realtime)
            </div>
            <table className="w-full text-left border-collapse">
              <thead>
                <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                  <th className="p-3 w-12 text-center">STT</th>
                  <SortableTh label="Địa chỉ IP" sortKey="ip" sortState={recentIpSort.sortState} onSort={recentIpSort.toggleSort} />
                  <SortableTh label="Truy cập cuối" sortKey="last_seen_at" sortState={recentIpSort.sortState} onSort={recentIpSort.toggleSort} />
                  <SortableTh label="Số request" sortKey="request_count" sortState={recentIpSort.sortState} onSort={recentIpSort.toggleSort} />
                  <SortableTh label="Endpoint gần nhất" sortKey="last_path" sortState={recentIpSort.sortState} onSort={recentIpSort.toggleSort} />
                  <SortableTh label="Trạng thái" sortKey="is_blocked" sortState={recentIpSort.sortState} onSort={recentIpSort.toggleSort} />
                  <th className="p-3 text-right">Thao tác</th>
                </tr>
              </thead>
              <tbody>
                {!securityData || securityData.recent.length === 0 ? (
                  <tr><td colSpan={7} className="p-6 text-center text-slate-400">Chưa ghi nhận IP truy cập nào.</td></tr>
                ) : (
                  recentIpSort.sortedRows.map((r, idx) => (
                    <tr key={r.ip} className="border-b border-slate-100 dark:border-slate-800/70">
                      <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                      <td className="p-3 font-mono font-bold">{r.ip}</td>
                      <td className="p-3 font-mono">{formatDateTimeVN(r.last_seen_at)}</td>
                      <td className="p-3 font-mono">{r.request_count}</td>
                      <td className="p-3 font-mono text-slate-500">{r.last_path}</td>
                      <td className="p-3">
                        <span
                          className={`px-2 py-0.5 rounded-full text-[10px] font-semibold ${
                            r.is_blocked ? 'bg-rose-100 text-rose-700' : 'bg-emerald-100 text-emerald-700'
                          }`}
                        >
                          {r.is_blocked ? 'Đang bị chặn' : 'Bình thường'}
                        </span>
                      </td>
                      <td className="p-3 text-right">
                        {r.is_blocked ? (
                          <button
                            onClick={() => handleUnblockIp(r.ip)}
                            className="px-2 py-1 rounded border border-emerald-300 text-emerald-700 hover:bg-emerald-50"
                          >
                            Gỡ chặn
                          </button>
                        ) : (
                          <button
                            onClick={() => handleBlockIp(r.ip, 'Chặn từ danh sách IP gần đây', 30)}
                            className="px-2 py-1 rounded border border-rose-300 text-rose-700 hover:bg-rose-50"
                          >
                            Chặn 30p
                          </button>
                        )}
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {createOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleCreateUser}
            className="w-full max-w-sm bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3 shadow-xl text-xs"
          >
            <h3 className="text-base font-bold">Thêm Tài khoản mới</h3>
            <div>
              <label className="block font-medium mb-1">Tên đăng nhập *</label>
              <input
                value={uUsername}
                onChange={(e) => setUUsername(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Mật khẩu *</label>
              <input
                type="password"
                value={uPassword}
                onChange={(e) => setUPassword(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Họ tên *</label>
              <input
                value={uFullName}
                onChange={(e) => setUFullName(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Vai trò</label>
              <select
                value={user.role === 'admin' ? uRole : 'hr'}
                disabled={user.role !== 'admin'}
                onChange={(e) => setURole(e.target.value as 'admin' | 'hr' | 'manager')}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 disabled:opacity-60"
              >
                <option value="hr">Nhân sự (HR)</option>
                {user.role === 'admin' && (
                  <>
                    <option value="manager">Trưởng phòng (Manager)</option>
                    <option value="admin">Quản trị (Admin)</option>
                  </>
                )}
              </select>
            </div>
            {uRole === 'manager' && (
              <div>
                <label className="block font-medium mb-1">Phòng ban phụ trách</label>
                <select
                  value={uDeptId}
                  onChange={(e) => setUDeptId(e.target.value)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  <option value="">-- Chọn phòng ban --</option>
                  {departments.map((d) => (
                    <option key={d.id} value={d.id}>{d.name}</option>
                  ))}
                </select>
              </div>
            )}
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setCreateOpen(false)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Hủy
              </button>
              <button type="submit" className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold">
                Tạo tài khoản
              </button>
            </div>
          </form>
        </div>
      )}

      {resetUserId && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleResetPassword}
            className="w-full max-w-sm bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3 shadow-xl text-xs"
          >
            <h3 className="text-base font-bold">Đặt lại mật khẩu</h3>
            <div>
              <label className="block font-medium mb-1">Mật khẩu mới (tối thiểu 6 ký tự) *</label>
              <input
                type="password"
                value={resetPw}
                onChange={(e) => setResetPw(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
              />
            </div>
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setResetUserId(null)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Hủy
              </button>
              <button type="submit" className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold">
                Lưu mật khẩu
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
};
