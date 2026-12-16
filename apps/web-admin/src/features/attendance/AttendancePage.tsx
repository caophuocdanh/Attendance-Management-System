import React, { useCallback, useEffect, useState } from 'react';
import { CalendarClock, Download, Fingerprint, RefreshCw, Search, UserPlus } from 'lucide-react';
import { apiFetch, apiFetchPaginated, getAccessToken } from '../../lib/api';
import { formatDateTimeVN } from '../../lib/dateTime';
import { useToast } from '../../app/ToastProvider';
import { DepartmentItem } from '../departments/DepartmentsPage';
import { DeviceItem } from '../devices/DevicesPage';
import { DailyTimesheetsPanel, LeavesClosuresPanel, ShiftsHolidaysPanel } from './AttendanceOpsPanels';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';

interface RawAttendanceRow {
  id: number;
  device_id: string;
  device_name?: string | null;
  enroll_id: number;
  employee_id?: string | null;
  employee_code?: string | null;
  full_name?: string | null;
  mcc_name?: string | null;
  department_name?: string | null;
  punch_time: string;
  verify_mode: string;
  in_out_state?: number | null;
}

function toYmd(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

function formatInOutState(state?: number | null): { label: string; cls: string } {
  switch (state) {
    case 0:
      return { label: 'Vào', cls: 'bg-emerald-100 text-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-300' };
    case 1:
      return { label: 'Ra', cls: 'bg-sky-100 text-sky-700 dark:bg-sky-950/60 dark:text-sky-300' };
    case 2:
      return { label: 'Ra ngoài', cls: 'bg-amber-100 text-amber-700 dark:bg-amber-950/60 dark:text-amber-300' };
    case 3:
      return { label: 'Vào lại', cls: 'bg-indigo-100 text-indigo-700 dark:bg-indigo-950/60 dark:text-indigo-300' };
    case 4:
      return { label: 'Tăng ca vào', cls: 'bg-purple-100 text-purple-700 dark:bg-purple-950/60 dark:text-purple-300' };
    case 5:
      return { label: 'Tăng ca ra', cls: 'bg-pink-100 text-pink-700 dark:bg-pink-950/60 dark:text-pink-300' };
    default:
      return { label: '—', cls: 'bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400' };
  }
}

export const AttendancePage: React.FC = () => {
  const { pushToast } = useToast();
  const [subTab, setSubTab] = useState<'raw' | 'daily' | 'shifts' | 'leaves'>('raw');
  const [rows, setRows] = useState<RawAttendanceRow[]>([]);
  const [devices, setDevices] = useState<DeviceItem[]>([]);
  const [departments, setDepartments] = useState<DepartmentItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [pullingAll, setPullingAll] = useState(false);

  const [dateFrom, setDateFrom] = useState('');
  const [dateTo, setDateTo] = useState('');
  const [deviceId, setDeviceId] = useState('');
  const [deptId, setDeptId] = useState('');
  const [verifyMode, setVerifyMode] = useState('');
  const [inOutState, setInOutState] = useState('');
  const [unassignedOnly, setUnassignedOnly] = useState(false);
  const [search, setSearch] = useState('');

  const [page, setPage] = useState(1);
  const [limit, setLimit] = useState(50);
  const [total, setTotal] = useState(0);

  // Quick-assign modal cho Enroll ID chưa có hồ sơ nhân viên
  const [assignEnrollId, setAssignEnrollId] = useState<number | null>(null);
  const [assignCode, setAssignCode] = useState('');
  const [assignName, setAssignName] = useState('');
  const [assignDeptId, setAssignDeptId] = useState('');

  const buildFilterQs = useCallback(
    (includePaging: boolean) => {
      const qs = new URLSearchParams();
      if (dateFrom) qs.set('date_from', dateFrom);
      if (dateTo) qs.set('date_to', dateTo);
      if (deviceId) qs.set('device_id', deviceId);
      if (deptId) qs.set('department_id', deptId);
      if (verifyMode) qs.set('verify_mode', verifyMode);
      if (inOutState) qs.set('in_out_state', inOutState);
      if (unassignedOnly) qs.set('unassigned_only', 'true');
      if (search.trim()) qs.set('search', search.trim());
      if (includePaging) {
        qs.set('page', String(page));
        qs.set('limit', String(limit));
      }
      return qs;
    },
    [dateFrom, dateTo, deviceId, deptId, verifyMode, inOutState, unassignedOnly, search, page, limit]
  );

  const loadData = useCallback(async () => {
    setLoading(true);
    try {
      const qs = buildFilterQs(true);
      const [rawRes, devList, deptList] = await Promise.all([
        apiFetchPaginated<RawAttendanceRow[]>(`/attendance/raw?${qs}`),
        apiFetch<DeviceItem[]>('/devices'),
        apiFetch<DepartmentItem[]>('/departments'),
      ]);
      setRows(rawRes.data);
      setTotal(rawRes.meta.total);
      setDevices(devList);
      setDepartments(deptList);
    } catch (err) {
      pushToast('Không tải được dữ liệu chấm công', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [buildFilterQs, pushToast]);

  useEffect(() => {
    loadData();
  }, [loadData]);

  const {
    sortedRows: sortedRows,
    sortState,
    toggleSort,
  } = useTableSort(rows, {
    punch_time: (r) => r.punch_time,
    enroll_id: (r) => r.enroll_id,
    full_name: (r) => r.full_name || '',
    department: (r) => r.department_name || '',
    device: (r) => r.device_name || r.device_id,
    verify_mode: (r) => r.verify_mode,
    in_out_state: (r) => r.in_out_state ?? 99,
  });

  const applyPreset = (preset: 'today' | '7days' | 'month' | 'clear') => {
    const now = new Date();
    setPage(1);
    if (preset === 'clear') {
      setDateFrom('');
      setDateTo('');
      setDeviceId('');
      setDeptId('');
      setVerifyMode('');
      setSearch('');
      return;
    }
    const end = toYmd(now);
    if (preset === 'today') {
      setDateFrom(end);
      setDateTo(end);
    } else if (preset === '7days') {
      const start = new Date(now);
      start.setDate(now.getDate() - 6);
      setDateFrom(toYmd(start));
      setDateTo(end);
    } else if (preset === 'month') {
      setDateFrom(`${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-01`);
      setDateTo(end);
    }
  };

  const handlePullAll = async () => {
    setPullingAll(true);
    try {
      const res = await apiFetch<{ message?: string }>('/devices/pull-all-logs', { method: 'POST' });
      pushToast(res?.message || 'Đã bắt đầu tải công lần lượt từng máy chấm công', 'info');
      setTimeout(loadData, 2500);
    } catch (err) {
      pushToast('Không thể tải công từ MCC', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setPullingAll(false);
    }
  };

  const handleExportCsv = async () => {
    try {
      const token = getAccessToken();
      const qs = buildFilterQs(false);
      const resp = await fetch(`/api/v1/attendance/raw/export?${qs}`, {
        headers: token ? { Authorization: `Bearer ${token}` } : {},
      });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const blob = await resp.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `du_lieu_cham_cong_${dateFrom || 'all'}_${dateTo || 'all'}.csv`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      pushToast('Đã xuất file CSV dữ liệu chấm công', 'success');
    } catch (err) {
      pushToast('Xuất CSV thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleQuickAssign = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!assignEnrollId || !assignCode.trim() || !assignName.trim()) return;
    try {
      await apiFetch('/employees', {
        method: 'POST',
        body: JSON.stringify({
          employee_code: assignCode.trim(),
          enroll_id: assignEnrollId,
          full_name: assignName.trim(),
          department_id: assignDeptId || null,
        }),
      });
      pushToast(`Đã tạo hồ sơ cho Enroll ID #${assignEnrollId}`, 'success');
      setAssignEnrollId(null);
      setAssignDeptId('');
      await loadData();
    } catch (err) {
      pushToast('Tạo hồ sơ thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const totalPages = Math.max(1, Math.ceil(total / limit));

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-2 bg-white dark:bg-slate-900 p-2 rounded-xl border border-slate-200 dark:border-slate-800 text-xs">
        {[
          { k: 'raw', l: 'Dữ liệu Chấm công' },
          { k: 'daily', l: 'Bảng công ngày (Tính công)' },
          { k: 'shifts', l: 'Ca làm việc & Ngày lễ' },
          { k: 'leaves', l: 'Đơn từ & Chốt công tháng' },
        ].map((t) => (
          <button
            key={t.k}
            onClick={() => setSubTab(t.k as any)}
            className={`px-3 py-1.5 rounded-lg font-semibold ${
              subTab === t.k ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
            }`}
          >
            {t.l}
          </button>
        ))}
      </div>

      {subTab === 'daily' ? (
        <DailyTimesheetsPanel />
      ) : subTab === 'shifts' ? (
        <ShiftsHolidaysPanel />
      ) : subTab === 'leaves' ? (
        <LeavesClosuresPanel />
      ) : (
        <>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold">Dữ liệu Chấm công</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Hiển thị danh sách nhân viên và toàn bộ lượt chấm công đã tải từ các máy chấm công
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={handlePullAll}
            disabled={pullingAll}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent text-white text-xs font-semibold hover:opacity-95 disabled:opacity-60"
          >
            <Download className={`h-3.5 w-3.5 ${pullingAll ? 'animate-bounce' : ''}`} />
            {pullingAll ? 'Đang gửi...' : 'Tải công tất cả MCC'}
          </button>
          <button
            onClick={handleExportCsv}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <Download className="h-3.5 w-3.5" /> Xuất CSV
          </button>
          <button
            onClick={loadData}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} /> Làm mới
          </button>
        </div>
      </div>

      {/* Bộ lọc + Chọn nhanh khoảng ngày */}
      <div className="bg-white dark:bg-slate-900 p-3 rounded-xl border border-slate-200 dark:border-slate-800 space-y-2.5 text-xs">
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative">
            <Search className="h-3.5 w-3.5 absolute left-2.5 top-2 text-slate-400" />
            <input
              value={search}
              onChange={(e) => {
                setSearch(e.target.value);
                setPage(1);
              }}
              placeholder="Tìm tên, tên MCC, mã NV, Enroll..."
              className="pl-8 pr-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-transparent w-52"
            />
          </div>
          <input
            type="date"
            value={dateFrom}
            onChange={(e) => {
              setDateFrom(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
          />
          <span className="text-slate-400">→</span>
          <input
            type="date"
            value={dateTo}
            onChange={(e) => {
              setDateTo(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
          />
          <select
            value={deviceId}
            onChange={(e) => {
              setDeviceId(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value="">Tất cả MCC</option>
            {devices.map((d) => (
              <option key={d.id} value={d.id}>{d.name}</option>
            ))}
          </select>
          <select
            value={deptId}
            onChange={(e) => {
              setDeptId(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value="">Tất cả phòng ban</option>
            {departments.map((d) => (
              <option key={d.id} value={d.id}>{d.name}</option>
            ))}
          </select>
          <select
            value={verifyMode}
            onChange={(e) => {
              setVerifyMode(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value="">Tất cả phương thức</option>
            <option value="fingerprint">Vân tay (fingerprint)</option>
            <option value="face">Khuôn mặt (face)</option>
            <option value="card">Thẻ từ (card)</option>
            <option value="password">Mật khẩu (password)</option>
          </select>
          <select
            value={inOutState}
            onChange={(e) => {
              setInOutState(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value="">Tất cả Vào/Ra</option>
            <option value="0">Vào (0)</option>
            <option value="1">Ra (1)</option>
            <option value="2">Ra ngoài (2)</option>
            <option value="3">Vào lại (3)</option>
            <option value="4">Tăng ca vào (4)</option>
            <option value="5">Tăng ca ra (5)</option>
          </select>
          <label className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 cursor-pointer select-none">
            <input
              type="checkbox"
              checked={unassignedOnly}
              onChange={(e) => {
                setUnassignedOnly(e.target.checked);
                setPage(1);
              }}
            />
            <span>Chưa gán NV</span>
          </label>
          {(search || dateFrom || dateTo || deviceId || deptId || verifyMode || inOutState || unassignedOnly) && (
            <button
              onClick={() => {
                setSearch('');
                setDateFrom('');
                setDateTo('');
                setDeviceId('');
                setDeptId('');
                setVerifyMode('');
                setInOutState('');
                setUnassignedOnly(false);
                setPage(1);
              }}
              className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-500"
            >
              Đặt lại lọc
            </button>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
          <span className="text-slate-400 mr-1">Lọc nhanh:</span>
          <button
            onClick={() => applyPreset('today')}
            className="px-2 py-0.5 rounded border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            Hôm nay
          </button>
          <button
            onClick={() => applyPreset('7days')}
            className="px-2 py-0.5 rounded border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            7 ngày qua
          </button>
          <button
            onClick={() => applyPreset('month')}
            className="px-2 py-0.5 rounded border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            Tháng này
          </button>
          <button
            onClick={() => applyPreset('clear')}
            className="px-2 py-0.5 rounded text-slate-500 hover:text-rose-500"
          >
            Xóa bộ lọc
          </button>
        </div>
      </div>

      {/* Bảng dữ liệu chấm công */}
      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
        <table className="w-full text-left border-collapse text-xs">
          <thead>
            <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
              <th className="p-3 w-12 text-center">STT</th>
              <SortableTh label="Thời gian chấm" sortKey="punch_time" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Enroll ID" sortKey="enroll_id" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Nhân viên" sortKey="full_name" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Phòng ban" sortKey="department" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Máy chấm công" sortKey="device" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Phương thức" sortKey="verify_mode" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Vào / Ra" sortKey="in_out_state" sortState={sortState} onSort={toggleSort} />
            </tr>
          </thead>
          <tbody>
            {loading ? (
              <tr><td colSpan={8} className="p-6 text-center text-slate-400">Đang tải...</td></tr>
            ) : rows.length === 0 ? (
              <tr>
                <td colSpan={8} className="p-6 text-center text-slate-400">
                  Chưa có dữ liệu chấm công nào khớp bộ lọc. Hãy bấm "Tải công tất cả MCC" hoặc vào mục Máy chấm công.
                </td>
              </tr>
            ) : (
              sortedRows.map((r, idx) => {
                const st = formatInOutState(r.in_out_state);
                return (
                  <tr
                    key={r.id}
                    className="border-b border-slate-100 dark:border-slate-800/70 hover:bg-slate-50/70 dark:hover:bg-slate-800/30"
                  >
                    <td className="p-3 text-center font-mono text-slate-400">{(page - 1) * limit + idx + 1}</td>
                    <td className="p-3 font-mono font-semibold text-slate-900 dark:text-slate-100 flex items-center gap-1.5">
                      <CalendarClock className="h-3.5 w-3.5 text-accent" />
                      {formatDateTimeVN(r.punch_time)}
                    </td>
                    <td className="p-3 font-mono font-bold text-accent">#{r.enroll_id}</td>
                    <td className="p-3">
                      {r.full_name ? (
                        <div>
                          <div className="font-semibold">{r.full_name}</div>
                          <div className="flex flex-wrap items-center gap-1.5 mt-0.5">
                            <span className="text-[11px] font-mono text-slate-500">{r.employee_code}</span>
                            <span className="text-[10px] px-1.5 py-0.5 rounded bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300">
                              MCC: {r.mcc_name || r.full_name}
                            </span>
                          </div>
                        </div>
                      ) : (
                        <button
                          onClick={() => {
                            setAssignEnrollId(r.enroll_id);
                            setAssignCode(`NV${String(r.enroll_id).padStart(4, '0')}`);
                            setAssignName('');
                            setAssignDeptId('');
                          }}
                          className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-amber-100 text-amber-800 dark:bg-amber-950/50 dark:text-amber-300 text-[11px] font-medium hover:underline"
                        >
                          <UserPlus className="h-3 w-3" /> Chưa gán NV (Tạo nhanh)
                        </button>
                      )}
                    </td>
                    <td className="p-3">{r.department_name || '—'}</td>
                    <td className="p-3">{r.device_name || r.device_id}</td>
                    <td className="p-3">
                      <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-slate-100 dark:bg-slate-800 text-[11px]">
                        <Fingerprint className="h-3 w-3 text-accent" />
                        {r.verify_mode}
                      </span>
                    </td>
                    <td className="p-3">
                      <span className={`px-2 py-0.5 rounded-full text-[11px] font-medium ${st.cls}`}>
                        {st.label}
                      </span>
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>

      {/* Thanh phân trang 50 item/trang */}
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-slate-500">
        <div>
          Tổng <strong className="text-slate-900 dark:text-slate-100">{total.toLocaleString('vi-VN')}</strong> lượt chấm công · Trang{' '}
          <strong>{page}</strong> / {totalPages}
        </div>
        <div className="flex items-center gap-2">
          <select
            value={limit}
            onChange={(e) => {
              setLimit(Number(e.target.value));
              setPage(1);
            }}
            className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value={50}>50 / trang</option>
            <option value={100}>100 / trang</option>
            <option value={200}>200 / trang</option>
          </select>
          <button
            disabled={page <= 1}
            onClick={() => setPage((p) => Math.max(1, p - 1))}
            className="px-2.5 py-1 rounded border border-slate-300 dark:border-slate-700 disabled:opacity-40"
          >
            Trang trước
          </button>
          <button
            disabled={page >= totalPages}
            onClick={() => setPage((p) => p + 1)}
            className="px-2.5 py-1 rounded border border-slate-300 dark:border-slate-700 disabled:opacity-40"
          >
            Trang sau
          </button>
        </div>
      </div>

      {assignEnrollId !== null && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleQuickAssign}
            className="w-full max-w-sm bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3 shadow-xl text-xs"
          >
            <h3 className="text-base font-bold">Gán nhân viên cho Enroll ID #{assignEnrollId}</h3>
            <div>
              <label className="block font-medium mb-1">Mã nhân viên *</label>
              <input
                value={assignCode}
                onChange={(e) => setAssignCode(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Họ và tên *</label>
              <input
                value={assignName}
                onChange={(e) => setAssignName(e.target.value)}
                placeholder="Nguyễn Văn A"
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Phòng ban</label>
              <select
                value={assignDeptId}
                onChange={(e) => setAssignDeptId(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="">-- Chưa gán --</option>
                {departments.map((d) => (
                  <option key={d.id} value={d.id}>{d.name}</option>
                ))}
              </select>
            </div>
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setAssignEnrollId(null)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Hủy
              </button>
              <button type="submit" className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold">
                Lưu hồ sơ
              </button>
            </div>
          </form>
        </div>
      )}
        </>
      )}
    </div>
  );
};
