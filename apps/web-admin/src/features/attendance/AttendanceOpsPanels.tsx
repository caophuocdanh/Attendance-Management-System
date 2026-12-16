import React, { useCallback, useEffect, useState } from 'react';
import { Calculator, CalendarCheck, CalendarClock, Check, Clock, Lock, Plus, Trash2, Unlock, X } from 'lucide-react';
import { apiFetch, apiFetchPaginated } from '../../lib/api';
import { formatDateTimeVN } from '../../lib/dateTime';
import { useToast } from '../../app/ToastProvider';
import { DepartmentItem } from '../departments/DepartmentsPage';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';
import { getAttendanceSymbolBadgeClass } from '../../lib/attendanceSymbols';

interface ShiftScheduleItem {
  id: string;
  employee_id: string;
  employee_code: string;
  full_name: string;
  department_name?: string | null;
  shift_id: string;
  shift_code: string;
  shift_name: string;
  schedule_type: 'date_range' | 'weekday' | string;
  date_from?: string | null;
  date_to?: string | null;
  weekdays?: string | null;
  note?: string | null;
  created_at: string;
}

const WEEKDAY_LABELS: { num: number; label: string }[] = [
  { num: 1, label: 'T2' },
  { num: 2, label: 'T3' },
  { num: 3, label: 'T4' },
  { num: 4, label: 'T5' },
  { num: 5, label: 'T6' },
  { num: 6, label: 'T7' },
  { num: 7, label: 'CN' },
];

function formatWeekdaysVi(raw?: string | null): string {
  if (!raw) return '—';
  const map = new Map(WEEKDAY_LABELS.map((w) => [String(w.num), w.label]));
  return raw
    .split(',')
    .map((s) => map.get(s.trim()) || s.trim())
    .join(', ');
}

export interface ShiftItem {
  id: string;
  code: string;
  name: string;
  shift_type: string;
  start_time: string;
  end_time: string;
  break_start?: string | null;
  break_end?: string | null;
  required_hours: number;
  grace_late_minutes: number;
  grace_early_minutes: number;
  round_minutes: number;
  ot_min_minutes: number;
  is_overnight: boolean;
}

interface HolidayItem {
  id: string;
  date: string;
  name: string;
  ot_multiplier: number;
}

interface DailyTimesheetItem {
  id: string;
  employee_id: string;
  employee_code: string;
  enroll_id: number;
  full_name: string;
  mcc_name?: string | null;
  department_name?: string | null;
  work_date: string;
  shift_name?: string | null;
  check_in?: string | null;
  check_out?: string | null;
  work_units: number;
  worked_minutes: number;
  late_minutes: number;
  early_leave_minutes: number;
  ot_normal_minutes: number;
  ot_weekend_minutes: number;
  ot_holiday_minutes: number;
  symbol: string;
  status: string;
  is_manually_adjusted: boolean;
  is_locked: boolean;
}

interface LeaveItem {
  id: string;
  employee_id: string;
  employee_code: string;
  full_name: string;
  department_name?: string | null;
  leave_type: string;
  start_date: string;
  end_date: string;
  total_days: number;
  reason?: string | null;
  status: string;
  created_at: string;
}

interface ClosureItem {
  id: string;
  year_month: string;
  closed_by: string;
  closed_at: string;
  notes?: string | null;
}

export const DailyTimesheetsPanel: React.FC = () => {
  const { pushToast } = useToast();
  const now = new Date();
  const ymStart = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-01`;
  const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;

  const [dateFrom, setDateFrom] = useState(ymStart);
  const [dateTo, setDateTo] = useState(today);
  const [deptId, setDeptId] = useState('');
  const [statusFilter, setStatusFilter] = useState('');
  const [search, setSearch] = useState('');
  const [page, setPage] = useState(1);
  const [total, setTotal] = useState(0);
  const [rows, setRows] = useState<DailyTimesheetItem[]>([]);
  const [depts, setDepts] = useState<DepartmentItem[]>([]);
  const [calculating, setCalculating] = useState(false);

  const [adjRow, setAdjRow] = useState<DailyTimesheetItem | null>(null);
  const [adjIn, setAdjIn] = useState('');
  const [adjOut, setAdjOut] = useState('');
  const [adjSym, setAdjSym] = useState('');
  const [adjUnits, setAdjUnits] = useState('1');
  const [adjReason, setAdjReason] = useState('');

  const load = useCallback(async () => {
    try {
      const qs = new URLSearchParams({
        date_from: dateFrom,
        date_to: dateTo,
        page: String(page),
        limit: '50',
      });
      if (deptId) qs.set('department_id', deptId);
      if (statusFilter) qs.set('status', statusFilter);
      if (search.trim()) qs.set('search', search.trim());
      const [res, dList] = await Promise.all([
        apiFetchPaginated<DailyTimesheetItem[]>(`/timesheets/daily?${qs}`),
        apiFetch<DepartmentItem[]>('/departments'),
      ]);
      setRows(res.data);
      setTotal(res.meta.total);
      setDepts(dList);
    } catch (err) {
      pushToast('Không tải được bảng công ngày', 'error', err instanceof Error ? err.message : String(err));
    }
  }, [dateFrom, dateTo, deptId, statusFilter, search, page, pushToast]);

  useEffect(() => {
    load();
  }, [load]);

  const {
    sortedRows: sortedDailyRows,
    sortState,
    toggleSort,
  } = useTableSort(rows, {
    work_date: (r) => r.work_date,
    full_name: (r) => r.full_name,
    shift_name: (r) => r.shift_name || '',
    check_in: (r) => r.check_in || '',
    work_units: (r) => r.work_units,
    late_minutes: (r) => r.late_minutes + r.early_leave_minutes,
    ot_minutes: (r) => r.ot_normal_minutes + r.ot_weekend_minutes + r.ot_holiday_minutes,
    symbol: (r) => r.symbol,
  });

  const handleCalculate = async () => {
    setCalculating(true);
    try {
      const res = await apiFetch<{ updated: number }>('/timesheets/calculate', {
        method: 'POST',
        body: JSON.stringify({
          date_from: dateFrom,
          date_to: dateTo,
          department_id: deptId || null,
          debounce_minutes: 5,
        }),
      });
      pushToast(`Đã tính công theo ca (${res.updated} bản ghi)`, 'success');
      await load();
    } catch (err) {
      pushToast('Tính công thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setCalculating(false);
    }
  };

  const handleAdjust = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!adjRow || !adjReason.trim()) {
      pushToast('Vui lòng nhập lý do điều chỉnh', 'warning');
      return;
    }
    try {
      await apiFetch(`/timesheets/daily/${adjRow.id}/adjust`, {
        method: 'POST',
        body: JSON.stringify({
          check_in: adjIn.trim() || null,
          check_out: adjOut.trim() || null,
          symbol: adjSym.trim() || null,
          work_units: Number(adjUnits) || 0,
          status: 'ok',
          reason: adjReason.trim(),
        }),
      });
      pushToast('Đã điều chỉnh bảng công ngày', 'success');
      setAdjRow(null);
      await load();
    } catch (err) {
      pushToast('Điều chỉnh thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2 bg-white dark:bg-slate-900 p-3 rounded-xl border border-slate-200 dark:border-slate-800">
        <div className="flex flex-wrap items-center gap-2">
          <input type="date" value={dateFrom} onChange={(e) => { setDateFrom(e.target.value); setPage(1); }} className="px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          <span>→</span>
          <input type="date" value={dateTo} onChange={(e) => { setDateTo(e.target.value); setPage(1); }} className="px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          <select value={deptId} onChange={(e) => { setDeptId(e.target.value); setPage(1); }} className="px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900">
            <option value="">Tất cả phòng ban</option>
            {depts.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
          </select>
          <select value={statusFilter} onChange={(e) => { setStatusFilter(e.target.value); setPage(1); }} className="px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900">
            <option value="">Tất cả trạng thái</option>
            <option value="ok">Đủ công</option>
            <option value="late">Đi muộn / Về sớm</option>
            <option value="missing_out">Thiếu giờ ra</option>
            <option value="absent">Vắng mặt</option>
            <option value="leave">Nghỉ phép</option>
            <option value="holiday">Ngày lễ</option>
          </select>
          <input value={search} onChange={(e) => { setSearch(e.target.value); setPage(1); }} placeholder="Tìm nhân viên..." className="px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent" />
        </div>
        <button onClick={handleCalculate} disabled={calculating} className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent text-white font-semibold disabled:opacity-60">
          <Calculator className="h-3.5 w-3.5" /> {calculating ? 'Đang tính...' : 'Tính công theo Ca'}
        </button>
      </div>

      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
        <table className="w-full text-left border-collapse">
          <thead>
            <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
              <th className="p-2.5 w-12 text-center">STT</th>
              <SortableTh label="Ngày" sortKey="work_date" sortState={sortState} onSort={toggleSort} className="p-2.5" />
              <SortableTh label="Nhân viên" sortKey="full_name" sortState={sortState} onSort={toggleSort} className="p-2.5" />
              <SortableTh label="Ca" sortKey="shift_name" sortState={sortState} onSort={toggleSort} className="p-2.5" />
              <SortableTh label="Vào / Ra" sortKey="check_in" sortState={sortState} onSort={toggleSort} className="p-2.5" />
              <SortableTh label="Công" sortKey="work_units" sortState={sortState} onSort={toggleSort} align="right" className="p-2.5" />
              <SortableTh label="Muộn / Sớm" sortKey="late_minutes" sortState={sortState} onSort={toggleSort} align="right" className="p-2.5" />
              <SortableTh label="OT (phút)" sortKey="ot_minutes" sortState={sortState} onSort={toggleSort} align="right" className="p-2.5" />
              <SortableTh label="Ký hiệu" sortKey="symbol" sortState={sortState} onSort={toggleSort} className="p-2.5" />
              <th className="p-2.5 text-right">Thao tác</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 ? (
              <tr><td colSpan={10} className="p-6 text-center text-slate-400">Chưa có bảng công ngày. Bấm "Tính công theo Ca" để tổng hợp từ dữ liệu quẹt thẻ.</td></tr>
            ) : (
              sortedDailyRows.map((r, idx) => (
                <tr key={r.id} className="border-b border-slate-100 dark:border-slate-800/70">
                  <td className="p-2.5 text-center font-mono text-slate-400">{(page - 1) * 50 + idx + 1}</td>
                  <td className="p-2.5 font-mono">{r.work_date}</td>
                  <td className="p-2.5">
                    <div className="font-semibold">{r.full_name}</div>
                    <div className="text-[11px] text-slate-500">{r.employee_code} · MCC: {r.mcc_name || r.full_name}</div>
                  </td>
                  <td className="p-2.5">{r.shift_name || 'Mặc định'}</td>
                  <td className="p-2.5 font-mono">{r.check_in || '—'} → {r.check_out || '—'}</td>
                  <td className="p-2.5 text-right font-mono font-bold">{r.work_units.toFixed(1)}</td>
                  <td className="p-2.5 text-right font-mono text-amber-600">{r.late_minutes}p / {r.early_leave_minutes}p</td>
                  <td className="p-2.5 text-right font-mono text-emerald-600">{r.ot_normal_minutes + r.ot_weekend_minutes + r.ot_holiday_minutes}p</td>
                  <td className="p-2.5">
                    <span className={`px-2 py-0.5 rounded border font-mono font-bold text-[11px] ${getAttendanceSymbolBadgeClass(r.symbol)}`}>{r.symbol}</span>
                    {r.is_manually_adjusted && <span className="ml-1 text-[10px] text-amber-600">(Tay)</span>}
                    {r.is_locked && <Lock className="inline h-3 w-3 ml-1 text-rose-500" />}
                  </td>
                  <td className="p-2.5 text-right">
                    {!r.is_locked && (
                      <button
                        onClick={() => {
                          setAdjRow(r);
                          setAdjIn(r.check_in || '08:00:00');
                          setAdjOut(r.check_out || '17:00:00');
                          setAdjSym(r.symbol || 'X');
                          setAdjUnits(String(r.work_units));
                          setAdjReason('');
                        }}
                        className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
                      >
                        Giải trình / Sửa
                      </button>
                    )}
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>

      <div className="flex items-center justify-between text-slate-500">
        <span>Tổng {total} dòng · Trang {page} / {Math.max(1, Math.ceil(total / 50))}</span>
        <div className="flex gap-2">
          <button disabled={page <= 1} onClick={() => setPage((p) => p - 1)} className="px-2.5 py-1 rounded border border-slate-300 dark:border-slate-700 disabled:opacity-40">Trang trước</button>
          <button disabled={page >= Math.max(1, Math.ceil(total / 50))} onClick={() => setPage((p) => p + 1)} className="px-2.5 py-1 rounded border border-slate-300 dark:border-slate-700 disabled:opacity-40">Trang sau</button>
        </div>
      </div>

      {adjRow && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form onSubmit={handleAdjust} className="w-full max-w-sm bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3 shadow-xl">
            <h3 className="font-bold text-sm">Điều chỉnh công: {adjRow.full_name} ({adjRow.work_date})</h3>
            <div className="grid grid-cols-2 gap-2">
              <div><label className="block mb-1">Giờ vào</label><input value={adjIn} onChange={(e) => setAdjIn(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" /></div>
              <div><label className="block mb-1">Giờ ra</label><input value={adjOut} onChange={(e) => setAdjOut(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" /></div>
              <div><label className="block mb-1">Ký hiệu</label><input value={adjSym} onChange={(e) => setAdjSym(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" /></div>
              <div><label className="block mb-1">Ngày công</label><input type="number" step="0.5" value={adjUnits} onChange={(e) => setAdjUnits(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" /></div>
            </div>
            <div><label className="block mb-1">Lý do giải trình *</label><input value={adjReason} onChange={(e) => setAdjReason(e.target.value)} placeholder="VD: Quên chấm công, đi công tác..." className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent" /></div>
            <div className="flex justify-end gap-2">
              <button type="button" onClick={() => setAdjRow(null)} className="px-3 py-1.5 rounded border border-slate-300 dark:border-slate-700">Hủy</button>
              <button type="submit" className="px-3 py-1.5 rounded bg-accent text-white font-semibold">Lưu điều chỉnh</button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
};

export const ShiftsHolidaysPanel: React.FC = () => {
  const { pushToast } = useToast();
  const [shifts, setShifts] = useState<ShiftItem[]>([]);
  const [holidays, setHolidays] = useState<HolidayItem[]>([]);

  const [editingShiftId, setEditingShiftId] = useState<string | null>(null);
  const [sCode, setSCode] = useState('');
  const [sName, setSName] = useState('');
  const [sType, setSType] = useState('fixed');
  const [sStart, setSStart] = useState('08:00');
  const [sEnd, setSEnd] = useState('17:00');
  const [sBreakStart, setSBreakStart] = useState('12:00');
  const [sBreakEnd, setSBreakEnd] = useState('13:00');
  const [sReqHours, setSReqHours] = useState('8');
  const [sGraceLate, setSGraceLate] = useState('15');
  const [sGraceEarly, setSGraceEarly] = useState('15');
  const [sRoundMin, setSRoundMin] = useState('15');
  const [sOtMin, setSOtMin] = useState('30');
  const [sOvernight, setSOvernight] = useState(false);

  const [hDate, setHDate] = useState('');
  const [hName, setHName] = useState('');

  // Phân ca nâng cao
  const [schedules, setSchedules] = useState<ShiftScheduleItem[]>([]);
  const [emps, setEmps] = useState<{ id: string; employee_code: string; full_name: string }[]>([]);
  const [depts, setDepts] = useState<DepartmentItem[]>([]);
  const [advTargetMode, setAdvTargetMode] = useState<'employee' | 'department'>('employee');
  const [advEmpId, setAdvEmpId] = useState('');
  const [advDeptId, setAdvDeptId] = useState('');
  const [advShiftId, setAdvShiftId] = useState('');
  const [advType, setAdvType] = useState<'weekday' | 'date_range'>('weekday');
  const [advWeekdays, setAdvWeekdays] = useState<number[]>([1, 2, 3, 4, 5]);
  const [advDateFrom, setAdvDateFrom] = useState('');
  const [advDateTo, setAdvDateTo] = useState('');
  const [advNote, setAdvNote] = useState('');
  const [advSaving, setAdvSaving] = useState(false);

  const scheduleSort = useTableSort(schedules, {
    full_name: (r) => r.full_name,
    department: (r) => r.department_name || '',
    shift_name: (r) => r.shift_name,
    schedule_type: (r) => r.schedule_type,
    rule: (r) => (r.schedule_type === 'date_range' ? `${r.date_from || ''}` : r.weekdays || ''),
  });

  const load = useCallback(async () => {
    try {
      const [sList, hList, scList, empRes, dList] = await Promise.all([
        apiFetch<ShiftItem[]>('/shifts'),
        apiFetch<HolidayItem[]>('/holidays'),
        apiFetch<ShiftScheduleItem[]>('/shift-schedules').catch(() => []),
        apiFetchPaginated<{ id: string; employee_code: string; full_name: string }[]>('/employees?limit=500').catch(() => ({ data: [], meta: { page: 1, limit: 500, total: 0 } })),
        apiFetch<DepartmentItem[]>('/departments').catch(() => []),
      ]);
      setShifts(sList);
      setHolidays(hList);
      setSchedules(scList);
      setEmps(empRes.data);
      setDepts(dList);
      if (sList.length > 0 && !advShiftId) setAdvShiftId(sList[0].id);
      if (empRes.data.length > 0 && !advEmpId) setAdvEmpId(empRes.data[0].id);
    } catch (err) {
      pushToast('Không tải được Ca & Ngày lễ', 'error', err instanceof Error ? err.message : String(err));
    }
  }, [advShiftId, advEmpId, pushToast]);

  useEffect(() => { load(); }, [load]);

  const handleAddShift = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      const payload = {
        code: sCode,
        name: sName,
        shift_type: sType,
        start_time: sStart,
        end_time: sEnd,
        break_start: sBreakStart || null,
        break_end: sBreakEnd || null,
        required_hours: Number(sReqHours) || 8,
        grace_late_minutes: Number(sGraceLate) || 0,
        grace_early_minutes: Number(sGraceEarly) || 0,
        round_minutes: Number(sRoundMin) || 0,
        ot_min_minutes: Number(sOtMin) || 30,
        is_overnight: sOvernight,
      };
      if (editingShiftId) {
        await apiFetch(`/shifts/${editingShiftId}`, {
          method: 'PUT',
          body: JSON.stringify(payload),
        });
        pushToast('Đã cập nhật Ca làm việc', 'success');
      } else {
        await apiFetch('/shifts', {
          method: 'POST',
          body: JSON.stringify(payload),
        });
        pushToast('Đã thêm Ca làm việc', 'success');
      }
      setEditingShiftId(null);
      setSCode('');
      setSName('');
      await load();
    } catch (err) { pushToast('Lưu ca thất bại', 'error', err instanceof Error ? err.message : String(err)); }
  };

  const handleAddHoliday = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await apiFetch('/holidays', { method: 'POST', body: JSON.stringify({ date: hDate, name: hName, ot_multiplier: 3.0 }) });
      pushToast('Đã thêm Ngày lễ', 'success');
      setHDate(''); setHName('');
      await load();
    } catch (err) { pushToast('Thêm ngày lễ thất bại', 'error', err instanceof Error ? err.message : String(err)); }
  };

  const toggleAdvWeekday = (day: number) => {
    setAdvWeekdays((prev) => (prev.includes(day) ? prev.filter((d) => d !== day) : [...prev, day].sort()));
  };

  const handleSaveAdvSchedule = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!advShiftId) {
      pushToast('Vui lòng chọn ca làm việc', 'warning');
      return;
    }
    setAdvSaving(true);
    try {
      const res = await apiFetch<{ created: number }>('/shift-schedules/bulk', {
        method: 'POST',
        body: JSON.stringify({
          employee_ids: advTargetMode === 'employee' && advEmpId ? [advEmpId] : null,
          department_id: advTargetMode === 'department' && advDeptId ? advDeptId : null,
          shift_id: advShiftId,
          schedule_type: advType,
          date_from: advDateFrom || null,
          date_to: advDateTo || null,
          weekdays: advType === 'weekday' ? advWeekdays : null,
          note: advNote || null,
        }),
      });
      pushToast(`Đã lưu lịch phân ca nâng cao (${res.created} quy tắc)`, 'success');
      setAdvNote('');
      await load();
    } catch (err) {
      pushToast('Lưu phân ca nâng cao thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setAdvSaving(false);
    }
  };

  return (
    <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 text-xs">
      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 space-y-3">
        <h3 className="font-bold text-sm flex items-center gap-1.5"><Clock className="h-4 w-4 text-accent" /> Ca làm việc</h3>
        <form onSubmit={handleAddShift} className="grid grid-cols-2 sm:grid-cols-4 gap-2">
          <input value={sCode} onChange={(e) => setSCode(e.target.value)} placeholder="Mã ca (HC)" className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          <input value={sName} onChange={(e) => setSName(e.target.value)} placeholder="Tên ca (Hành chính)" className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent sm:col-span-2" />
          <select value={sType} onChange={(e) => setSType(e.target.value)} className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900">
            <option value="fixed">Cố định</option>
            <option value="flexible">Linh hoạt</option>
            <option value="overnight">Ca đêm</option>
          </select>
          <div>
            <label className="block text-[10px] text-slate-400">Giờ vào</label>
            <input type="time" value={sStart} onChange={(e) => setSStart(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <div>
            <label className="block text-[10px] text-slate-400">Giờ ra</label>
            <input type="time" value={sEnd} onChange={(e) => setSEnd(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <div>
            <label className="block text-[10px] text-slate-400">Nghỉ từ</label>
            <input type="time" value={sBreakStart} onChange={(e) => setSBreakStart(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <div>
            <label className="block text-[10px] text-slate-400">Nghỉ đến</label>
            <input type="time" value={sBreakEnd} onChange={(e) => setSBreakEnd(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <div>
            <label className="block text-[10px] text-slate-400">Giờ chuẩn (h)</label>
            <input type="number" step="0.5" value={sReqHours} onChange={(e) => setSReqHours(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <div>
            <label className="block text-[10px] text-slate-400">Cho phép trễ (p)</label>
            <input type="number" min={0} value={sGraceLate} onChange={(e) => setSGraceLate(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <div>
            <label className="block text-[10px] text-slate-400">Cho phép sớm (p)</label>
            <input type="number" min={0} value={sGraceEarly} onChange={(e) => setSGraceEarly(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <div>
            <label className="block text-[10px] text-slate-400">OT tối thiểu (p)</label>
            <input type="number" min={0} value={sOtMin} onChange={(e) => setSOtMin(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <div>
            <label className="block text-[10px] text-slate-400">Làm tròn (p)</label>
            <input type="number" min={0} value={sRoundMin} onChange={(e) => setSRoundMin(e.target.value)} className="w-full px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
          <label className="flex items-center gap-1.5 pt-4 cursor-pointer">
            <input type="checkbox" checked={sOvernight} onChange={(e) => setSOvernight(e.target.checked)} />
            <span>Qua đêm</span>
          </label>
          <div className="sm:col-span-2 mt-3 flex items-center gap-1.5">
            <button type="submit" className="flex-1 inline-flex items-center justify-center gap-1 px-3 py-1.5 rounded bg-accent text-white font-semibold">
              <Plus className="h-3.5 w-3.5" /> {editingShiftId ? 'Cập nhật Ca' : 'Thêm Ca'}
            </button>
            {editingShiftId && (
              <button
                type="button"
                onClick={() => {
                  setEditingShiftId(null);
                  setSCode('');
                  setSName('');
                }}
                className="px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                Hủy
              </button>
            )}
          </div>
        </form>
        <div className="space-y-1.5">
          {shifts.map((s) => {
            const isDefault = s.id === 'default-shift';
            return (
              <div key={s.id} className="flex items-center justify-between p-2 rounded border border-slate-200 dark:border-slate-800">
                <div>
                  <div className="flex items-center gap-1.5 flex-wrap">
                    <strong className="font-mono">{s.code}</strong> · {s.name}
                    {isDefault && (
                      <span className="px-1.5 py-0.5 rounded bg-indigo-50 dark:bg-indigo-950/60 text-indigo-700 dark:text-indigo-300 text-[10px] font-semibold">
                        Mặc định
                      </span>
                    )}
                    <span className="text-slate-400">({s.start_time}–{s.end_time}, {s.required_hours}h)</span>
                  </div>
                  <div className="text-[10px] text-slate-400">
                    Trễ {s.grace_late_minutes}p · Sớm {s.grace_early_minutes}p · OT ≥ {s.ot_min_minutes}p · Làm tròn {s.round_minutes}p
                    {s.break_start && s.break_end ? ` · Nghỉ ${s.break_start}-${s.break_end}` : ''}
                  </div>
                </div>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => {
                      setEditingShiftId(s.id);
                      setSCode(s.code);
                      setSName(s.name);
                      setSType(s.shift_type);
                      setSStart(s.start_time);
                      setSEnd(s.end_time);
                      setSBreakStart(s.break_start || '');
                      setSBreakEnd(s.break_end || '');
                      setSReqHours(String(s.required_hours));
                      setSGraceLate(String(s.grace_late_minutes));
                      setSGraceEarly(String(s.grace_early_minutes));
                      setSRoundMin(String(s.round_minutes));
                      setSOtMin(String(s.ot_min_minutes));
                      setSOvernight(s.is_overnight);
                    }}
                    className="px-2 py-0.5 rounded border border-slate-300 dark:border-slate-700 text-[11px] hover:bg-slate-100 dark:hover:bg-slate-800"
                  >
                    Sửa / Đổi tên
                  </button>
                  {!isDefault && (
                    <button
                      onClick={async () => {
                        try {
                          await apiFetch(`/shifts/${s.id}`, { method: 'DELETE' });
                          await load();
                        } catch (err) {
                          pushToast('Không thể xóa ca', 'error', err instanceof Error ? err.message : String(err));
                        }
                      }}
                      className="text-rose-500 p-1"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </div>

      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 space-y-3">
        <h3 className="font-bold text-sm flex items-center gap-1.5"><CalendarCheck className="h-4 w-4 text-emerald-500" /> Ngày lễ / Nghỉ hưởng lương</h3>
        <form onSubmit={handleAddHoliday} className="flex gap-2">
          <input type="date" value={hDate} onChange={(e) => setHDate(e.target.value)} className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          <input value={hName} onChange={(e) => setHName(e.target.value)} placeholder="Tên ngày lễ (VD: Quốc khánh)" className="flex-1 px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent" />
          <button type="submit" className="inline-flex items-center gap-1 px-3 py-1.5 rounded bg-emerald-600 text-white font-semibold"><Plus className="h-3.5 w-3.5" /> Thêm</button>
        </form>
        <div className="space-y-1.5">
          {holidays.map((h) => (
            <div key={h.id} className="flex items-center justify-between p-2 rounded border border-slate-200 dark:border-slate-800">
              <div><strong className="font-mono">{h.date}</strong> · {h.name}</div>
              <button onClick={async () => { await apiFetch(`/holidays/${h.id}`, { method: 'DELETE' }); load(); }} className="text-rose-500 p-1"><Trash2 className="h-3.5 w-3.5" /></button>
            </div>
          ))}
        </div>
      </div>

      {/* Phân ca nâng cao theo Thứ trong tuần & Khoảng ngày */}
      <div className="lg:col-span-2 bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="font-bold text-sm flex items-center gap-1.5">
              <CalendarClock className="h-4 w-4 text-accent" /> Phân ca nâng cao (Theo Thứ trong tuần &amp; Khoảng ngày)
            </h3>
            <p className="text-[11px] text-slate-500">
              Ưu tiên áp dụng: Khoảng ngày → Thứ trong tuần → Ca mặc định của nhân viên.
            </p>
          </div>
        </div>

        <form onSubmit={handleSaveAdvSchedule} className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2.5 p-3 rounded-lg bg-slate-50/70 dark:bg-slate-800/40 border border-slate-200 dark:border-slate-800">
          <div>
            <label className="block text-[10px] text-slate-500 mb-1">Đối tượng áp dụng</label>
            <select
              value={advTargetMode}
              onChange={(e) => setAdvTargetMode(e.target.value as 'employee' | 'department')}
              className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
            >
              <option value="employee">Theo Nhân viên</option>
              <option value="department">Theo Phòng ban / Tất cả</option>
            </select>
          </div>
          <div>
            <label className="block text-[10px] text-slate-500 mb-1">
              {advTargetMode === 'employee' ? 'Chọn nhân viên' : 'Chọn phòng ban'}
            </label>
            {advTargetMode === 'employee' ? (
              <select
                value={advEmpId}
                onChange={(e) => setAdvEmpId(e.target.value)}
                className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                {emps.map((emp) => (
                  <option key={emp.id} value={emp.id}>{emp.employee_code} - {emp.full_name}</option>
                ))}
              </select>
            ) : (
              <select
                value={advDeptId}
                onChange={(e) => setAdvDeptId(e.target.value)}
                className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="">Tất cả nhân viên đang làm</option>
                {depts.map((d) => (
                  <option key={d.id} value={d.id}>{d.name}</option>
                ))}
              </select>
            )}
          </div>
          <div>
            <label className="block text-[10px] text-slate-500 mb-1">Ca làm việc áp dụng</label>
            <select
              value={advShiftId}
              onChange={(e) => setAdvShiftId(e.target.value)}
              className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
            >
              {shifts.map((s) => (
                <option key={s.id} value={s.id}>{s.code} · {s.name} ({s.start_time}-{s.end_time})</option>
              ))}
            </select>
          </div>
          <div>
            <label className="block text-[10px] text-slate-500 mb-1">Kiểu phân ca</label>
            <select
              value={advType}
              onChange={(e) => setAdvType(e.target.value as 'weekday' | 'date_range')}
              className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
            >
              <option value="weekday">Theo Thứ trong tuần (T2–CN)</option>
              <option value="date_range">Theo Khoảng ngày (VD: 1-15)</option>
            </select>
          </div>

          {advType === 'weekday' ? (
            <div className="sm:col-span-2 lg:col-span-4 flex flex-wrap items-center gap-2">
              <span className="text-[11px] font-medium text-slate-600 dark:text-slate-300">Chọn các thứ:</span>
              {WEEKDAY_LABELS.map((w) => (
                <label
                  key={w.num}
                  className={`inline-flex items-center gap-1 px-2.5 py-1 rounded border cursor-pointer select-none ${
                    advWeekdays.includes(w.num)
                      ? 'bg-accent text-white border-accent font-semibold'
                      : 'border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900'
                  }`}
                >
                  <input
                    type="checkbox"
                    className="hidden"
                    checked={advWeekdays.includes(w.num)}
                    onChange={() => toggleAdvWeekday(w.num)}
                  />
                  {w.label}
                </label>
              ))}
              <button
                type="button"
                onClick={() => setAdvWeekdays([1, 2, 3, 4, 5])}
                className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 text-[11px] hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                T2–T6
              </button>
              <button
                type="button"
                onClick={() => setAdvWeekdays([6, 7])}
                className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 text-[11px] hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                T7 + CN
              </button>
              <button
                type="button"
                onClick={() => setAdvWeekdays([1, 2, 3, 4, 5, 6, 7])}
                className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 text-[11px] hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                Cả tuần
              </button>
            </div>
          ) : null}

          <div>
            <label className="block text-[10px] text-slate-500 mb-1">
              {advType === 'date_range' ? 'Từ ngày *' : 'Hiệu lực từ ngày (tùy chọn)'}
            </label>
            <input
              type="date"
              value={advDateFrom}
              onChange={(e) => setAdvDateFrom(e.target.value)}
              className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono"
            />
          </div>
          <div>
            <label className="block text-[10px] text-slate-500 mb-1">
              {advType === 'date_range' ? 'Đến ngày *' : 'Hiệu lực đến ngày (tùy chọn)'}
            </label>
            <input
              type="date"
              value={advDateTo}
              onChange={(e) => setAdvDateTo(e.target.value)}
              className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono"
            />
          </div>
          <div>
            <label className="block text-[10px] text-slate-500 mb-1">Ghi chú</label>
            <input
              value={advNote}
              onChange={(e) => setAdvNote(e.target.value)}
              placeholder="VD: Ca xoay vòng tháng 12"
              className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
            />
          </div>
          <div className="flex items-end">
            <button
              type="submit"
              disabled={advSaving}
              className="w-full inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded bg-accent text-white font-semibold hover:opacity-95 disabled:opacity-50"
            >
              <Plus className="h-3.5 w-3.5" /> {advSaving ? 'Đang lưu...' : 'Gán lịch ca'}
            </button>
          </div>
        </form>

        <div className="overflow-x-auto">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                <th className="p-2.5 w-12 text-center">STT</th>
                <SortableTh label="Nhân viên" sortKey="full_name" sortState={scheduleSort.sortState} onSort={scheduleSort.toggleSort} className="p-2.5" />
                <SortableTh label="Phòng ban" sortKey="department" sortState={scheduleSort.sortState} onSort={scheduleSort.toggleSort} className="p-2.5" />
                <SortableTh label="Ca làm việc" sortKey="shift_name" sortState={scheduleSort.sortState} onSort={scheduleSort.toggleSort} className="p-2.5" />
                <SortableTh label="Loại" sortKey="schedule_type" sortState={scheduleSort.sortState} onSort={scheduleSort.toggleSort} className="p-2.5" />
                <SortableTh label="Lịch áp dụng" sortKey="rule" sortState={scheduleSort.sortState} onSort={scheduleSort.toggleSort} className="p-2.5" />
                <th className="p-2.5 text-right">Thao tác</th>
              </tr>
            </thead>
            <tbody>
              {scheduleSort.sortedRows.length === 0 ? (
                <tr>
                  <td colSpan={7} className="p-5 text-center text-slate-400">
                    Chưa có lịch phân ca nâng cao nào. Hệ thống đang dùng Ca mặc định của từng nhân viên.
                  </td>
                </tr>
              ) : (
                scheduleSort.sortedRows.map((sc, idx) => (
                  <tr key={sc.id} className="border-b border-slate-100 dark:border-slate-800/70">
                    <td className="p-2.5 text-center font-mono text-slate-400">{idx + 1}</td>
                    <td className="p-2.5">
                      <span className="font-semibold">{sc.full_name}</span>{' '}
                      <span className="font-mono text-[11px] text-slate-400">({sc.employee_code})</span>
                    </td>
                    <td className="p-2.5">{sc.department_name || '—'}</td>
                    <td className="p-2.5 font-semibold text-accent">{sc.shift_code} · {sc.shift_name}</td>
                    <td className="p-2.5">
                      <span className={`px-2 py-0.5 rounded-full text-[10px] font-semibold ${
                        sc.schedule_type === 'date_range'
                          ? 'bg-sky-100 text-sky-700 dark:bg-sky-950/60 dark:text-sky-300'
                          : 'bg-indigo-100 text-indigo-700 dark:bg-indigo-950/60 dark:text-indigo-300'
                      }`}>
                        {sc.schedule_type === 'date_range' ? 'Khoảng ngày' : 'Theo thứ'}
                      </span>
                    </td>
                    <td className="p-2.5 font-mono">
                      {sc.schedule_type === 'date_range'
                        ? `${sc.date_from || ''} → ${sc.date_to || ''}`
                        : `${formatWeekdaysVi(sc.weekdays)}${sc.date_from || sc.date_to ? ` (${sc.date_from || '...'}→${sc.date_to || '...'})` : ''}`}
                    </td>
                    <td className="p-2.5 text-right">
                      <button
                        onClick={async () => {
                          await apiFetch(`/shift-schedules/${sc.id}`, { method: 'DELETE' });
                          await load();
                        }}
                        className="text-rose-500 p-1 hover:bg-rose-50 dark:hover:bg-rose-950/30 rounded"
                        title="Xóa quy tắc"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};

export const LeavesClosuresPanel: React.FC = () => {
  const { pushToast } = useToast();
  const [leaves, setLeaves] = useState<LeaveItem[]>([]);
  const [closures, setClosures] = useState<ClosureItem[]>([]);
  const [emps, setEmps] = useState<{ id: string; employee_code: string; full_name: string }[]>([]);

  const [empId, setEmpId] = useState('');
  const [lType, setLType] = useState('annual');
  const [sDate, setSDate] = useState('');
  const [eDate, setEDate] = useState('');
  const [days, setDays] = useState('1');
  const [reason, setReason] = useState('');

  const now = new Date();
  const [closeYm, setCloseYm] = useState(`${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`);

  const load = useCallback(async () => {
    try {
      const [lv, cl, eRes] = await Promise.all([
        apiFetch<LeaveItem[]>('/leaves'),
        apiFetch<ClosureItem[]>('/monthly-closures'),
        apiFetch<{ id: string; employee_code: string; full_name: string }[]>('/employees?limit=200'),
      ]);
      setLeaves(lv);
      setClosures(cl);
      setEmps(eRes);
      if (eRes.length > 0 && !empId) setEmpId(eRes[0].id);
    } catch (err) {
      pushToast('Không tải được Đơn từ & Chốt công', 'error', err instanceof Error ? err.message : String(err));
    }
  }, [empId, pushToast]);

  useEffect(() => { load(); }, [load]);

  const handleCreateLeave = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await apiFetch('/leaves', {
        method: 'POST',
        body: JSON.stringify({ employee_id: empId, leave_type: lType, start_date: sDate, end_date: eDate, total_days: Number(days) || 1, reason }),
      });
      pushToast('Đã tạo đơn xin nghỉ phép', 'success');
      setReason('');
      await load();
    } catch (err) { pushToast('Tạo đơn thất bại', 'error', err instanceof Error ? err.message : String(err)); }
  };

  const handleCloseMonth = async () => {
    try {
      await apiFetch('/monthly-closures', { method: 'POST', body: JSON.stringify({ year_month: closeYm }) });
      pushToast(`Đã chốt sổ công tháng ${closeYm}`, 'success');
      await load();
    } catch (err) { pushToast('Chốt công thất bại', 'error', err instanceof Error ? err.message : String(err)); }
  };

  return (
    <div className="grid grid-cols-1 lg:grid-cols-3 gap-4 text-xs">
      <div className="lg:col-span-2 bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 space-y-3">
        <h3 className="font-bold text-sm">Đơn xin Nghỉ phép / Công tác</h3>
        <form onSubmit={handleCreateLeave} className="grid grid-cols-2 sm:grid-cols-3 gap-2">
          <select value={empId} onChange={(e) => setEmpId(e.target.value)} className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900">
            {emps.map((e) => <option key={e.id} value={e.id}>{e.employee_code} - {e.full_name}</option>)}
          </select>
          <select value={lType} onChange={(e) => setLType(e.target.value)} className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900">
            <option value="annual">Nghỉ phép năm</option>
            <option value="unpaid">Nghỉ không lương</option>
            <option value="compensatory">Nghỉ bù</option>
            <option value="ot_request">Đơn tăng ca (OT)</option>
            <option value="business_trip">Công tác</option>
          </select>
          <input type="number" step="0.5" value={days} onChange={(e) => setDays(e.target.value)} placeholder="Số ngày" className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          <input type="date" value={sDate} onChange={(e) => setSDate(e.target.value)} className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          <input type="date" value={eDate} onChange={(e) => setEDate(e.target.value)} className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          <button type="submit" className="px-3 py-1 rounded bg-accent text-white font-semibold">Tạo đơn</button>
          <input value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Lý do..." className="col-span-2 sm:col-span-3 px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent" />
        </form>
        <div className="space-y-1.5 max-h-72 overflow-y-auto thin-scroll">
          {leaves.map((l) => (
            <div key={l.id} className="flex items-center justify-between p-2 rounded border border-slate-200 dark:border-slate-800">
              <div>
                <div className="font-semibold">{l.full_name} ({l.employee_code}) · {l.leave_type} ({l.total_days} ngày)</div>
                <div className="text-[11px] text-slate-500">{l.start_date} → {l.end_date} {l.reason ? `· ${l.reason}` : ''}</div>
              </div>
              <div className="flex items-center gap-1.5">
                {l.status === 'pending' ? (
                  <>
                    <button onClick={async () => { await apiFetch(`/leaves/${l.id}/decide`, { method: 'POST', body: JSON.stringify({ status: 'approved' }) }); load(); }} className="p-1 rounded bg-emerald-600 text-white" title="Duyệt"><Check className="h-3.5 w-3.5" /></button>
                    <button onClick={async () => { await apiFetch(`/leaves/${l.id}/decide`, { method: 'POST', body: JSON.stringify({ status: 'rejected' }) }); load(); }} className="p-1 rounded bg-rose-600 text-white" title="Từ chối"><X className="h-3.5 w-3.5" /></button>
                  </>
                ) : (
                  <span className={`px-2 py-0.5 rounded-full text-[10px] font-bold uppercase ${l.status === 'approved' ? 'bg-emerald-100 text-emerald-700' : 'bg-rose-100 text-rose-700'}`}>{l.status}</span>
                )}
              </div>
            </div>
          ))}
        </div>
      </div>

      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 space-y-3">
        <h3 className="font-bold text-sm flex items-center gap-1.5"><Lock className="h-4 w-4 text-rose-500" /> Chốt sổ công tháng</h3>
        <div className="flex gap-2">
          <input type="month" value={closeYm} onChange={(e) => setCloseYm(e.target.value)} className="flex-1 px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          <button onClick={handleCloseMonth} className="px-3 py-1.5 rounded bg-rose-600 text-white font-semibold">Chốt tháng</button>
        </div>
        <div className="space-y-1.5">
          {closures.map((c) => (
            <div key={c.id} className="flex items-center justify-between p-2 rounded border border-slate-200 dark:border-slate-800">
              <div>
                <div className="font-mono font-bold">{c.year_month}</div>
                <div className="text-[10px] text-slate-400">Chốt lúc: {formatDateTimeVN(c.closed_at)}</div>
              </div>
              <button onClick={async () => { await apiFetch(`/monthly-closures/${c.year_month}`, { method: 'DELETE' }); load(); }} className="inline-flex items-center gap-1 px-2 py-1 rounded border border-slate-300 dark:border-slate-700" title="Mở khóa">
                <Unlock className="h-3 w-3" /> Mở khóa
              </button>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
