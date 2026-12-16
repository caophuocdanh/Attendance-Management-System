import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { Calculator, Download, FileSpreadsheet, RefreshCw, Search } from 'lucide-react';
import { apiFetch, apiFetchPaginated, getAccessToken } from '../../lib/api';
import { useToast } from '../../app/ToastProvider';
import { DepartmentItem } from '../departments/DepartmentsPage';
import { DeviceItem } from '../devices/DevicesPage';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';
import {
  ATTENDANCE_SYMBOL_LEGEND,
  getAttendanceSymbolBadgeClass,
  getAttendanceSymbolCellClass,
} from '../../lib/attendanceSymbols';

interface EmployeeAttendanceReportRow {
  employee_id: string;
  employee_code: string;
  enroll_id: number;
  full_name: string;
  mcc_name?: string | null;
  department_name?: string | null;
  worked_days: number;
  total_punches: number;
  late_days: number;
  early_leave_days: number;
  estimated_hours: number;
  work_units?: number;
  ot_normal_hours?: number;
  ot_weekend_hours?: number;
  ot_holiday_hours?: number;
  ot_weighted_hours?: number;
  absent_days?: number;
  leave_days?: number;
  missing_out_days?: number;
}

interface DailyTimesheetReportRow {
  id: string;
  employee_id: string;
  employee_code: string;
  enroll_id: number;
  full_name: string;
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
}

interface LeaveReportRow {
  id: string;
  employee_id: string;
  employee_code: string;
  full_name: string;
  leave_type: string;
  start_date: string;
  end_date: string;
  total_days: number;
  status: string;
  reason?: string | null;
}

interface AttendanceReportSummary {
  date_from: string;
  date_to: string;
  total_employees: number;
  total_worked_days: number;
  total_punches: number;
  total_late_days: number;
  total_estimated_hours: number;
  rows: EmployeeAttendanceReportRow[];
}

interface MonthlyMatrixEmployeeRow {
  employee_id: string;
  employee_code: string;
  enroll_id: number;
  full_name: string;
  mcc_name?: string | null;
  department_name?: string | null;
  days: string[];
  total_work_units: number;
  total_ot_hours: number;
  total_late_minutes: number;
}

interface MonthlyMatrixReport {
  year_month: string;
  days_in_month: number;
  rows: MonthlyMatrixEmployeeRow[];
}

export const ReportsPage: React.FC = () => {
  const { pushToast } = useToast();
  const today = new Date();
  const defaultFrom = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}-01`;
  const defaultTo = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}-${String(today.getDate()).padStart(2, '0')}`;
  const defaultYm = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}`;

  const [tab, setTab] = useState<'summary' | 'by_department' | 'matrix' | 'daily' | 'violations' | 'ot_leaves'>('summary');
  const [dateFrom, setDateFrom] = useState(defaultFrom);
  const [dateTo, setDateTo] = useState(defaultTo);
  const [yearMonth, setYearMonth] = useState(defaultYm);
  const [deptId, setDeptId] = useState('');
  const [deviceId, setDeviceId] = useState('');
  const [dailyStatus, setDailyStatus] = useState('');
  const [search, setSearch] = useState('');

  const [report, setReport] = useState<AttendanceReportSummary | null>(null);
  const [matrix, setMatrix] = useState<MonthlyMatrixReport | null>(null);
  const [dailyRows, setDailyRows] = useState<DailyTimesheetReportRow[]>([]);
  const [leaveRows, setLeaveRows] = useState<LeaveReportRow[]>([]);
  const [departments, setDepartments] = useState<DepartmentItem[]>([]);
  const [devices, setDevices] = useState<DeviceItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [calculating, setCalculating] = useState(false);

  const buildQueryString = useCallback(() => {
    const qs = new URLSearchParams();
    if (dateFrom) qs.set('date_from', dateFrom);
    if (dateTo) qs.set('date_to', dateTo);
    if (deptId) qs.set('department_id', deptId);
    if (deviceId) qs.set('device_id', deviceId);
    if (search.trim()) qs.set('search', search.trim());
    return qs.toString();
  }, [dateFrom, dateTo, deptId, deviceId, search]);

  const loadReport = useCallback(async () => {
    setLoading(true);
    try {
      const qs = buildQueryString();
      const mqs = new URLSearchParams({ year_month: yearMonth });
      if (deptId) mqs.set('department_id', deptId);
      if (search.trim()) mqs.set('search', search.trim());

      const dqs = new URLSearchParams();
      if (dateFrom) dqs.set('date_from', dateFrom);
      if (dateTo) dqs.set('date_to', dateTo);
      if (deptId) dqs.set('department_id', deptId);
      if (dailyStatus) dqs.set('status', dailyStatus);
      if (search.trim()) dqs.set('search', search.trim());
      dqs.set('limit', '500');

      const [rep, mat, dailyRes, lvList, deptList, devList] = await Promise.all([
        apiFetch<AttendanceReportSummary>(`/reports/attendance?${qs}`),
        apiFetch<MonthlyMatrixReport>(`/reports/monthly-matrix?${mqs}`),
        apiFetchPaginated<DailyTimesheetReportRow[]>(`/timesheets/daily?${dqs}`),
        apiFetch<LeaveReportRow[]>('/leaves'),
        apiFetch<DepartmentItem[]>('/departments'),
        apiFetch<DeviceItem[]>('/devices'),
      ]);
      setReport(rep);
      setMatrix(mat);
      setDailyRows(dailyRes.data);
      setLeaveRows(lvList);
      setDepartments(deptList);
      setDevices(devList);
    } catch (err) {
      pushToast('Không tải được báo cáo công', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [buildQueryString, yearMonth, deptId, dailyStatus, search, pushToast]);

  useEffect(() => {
    loadReport();
  }, [loadReport]);

  const violationRows = useMemo(
    () => dailyRows.filter((d) => d.late_minutes > 0 || d.early_leave_minutes > 0 || d.status === 'missing_out' || d.status === 'absent'),
    [dailyRows],
  );

  const summarySort = useTableSort(report?.rows ?? [], {
    enroll_id: (r) => r.enroll_id,
    full_name: (r) => r.full_name,
    department: (r) => r.department_name || '',
    worked_days: (r) => r.worked_days,
    work_units: (r) => r.work_units ?? r.worked_days,
    late_days: (r) => r.late_days + r.early_leave_days,
    absent_days: (r) => (r.absent_days ?? 0) + (r.leave_days ?? 0) + (r.missing_out_days ?? 0),
    estimated_hours: (r) => r.estimated_hours,
    ot_normal: (r) => (r.ot_normal_hours ?? 0) + (r.ot_weekend_hours ?? 0) + (r.ot_holiday_hours ?? 0),
    ot_weighted: (r) => r.ot_weighted_hours ?? 0,
  });

  const matrixSort = useTableSort(matrix?.rows ?? [], {
    full_name: (r) => r.full_name,
    total_work_units: (r) => r.total_work_units,
    total_ot_hours: (r) => r.total_ot_hours,
  });

  const dailySort = useTableSort(dailyRows, {
    work_date: (d) => d.work_date,
    full_name: (d) => d.full_name,
    department: (d) => d.department_name || '',
    shift_name: (d) => d.shift_name || '',
    check_in: (d) => d.check_in || '',
    check_out: (d) => d.check_out || '',
    work_units: (d) => d.work_units,
    late_minutes: (d) => d.late_minutes + d.early_leave_minutes,
    ot_minutes: (d) => d.ot_normal_minutes + d.ot_weekend_minutes + d.ot_holiday_minutes,
    symbol: (d) => d.symbol,
  });

  const violSort = useTableSort(violationRows, {
    work_date: (d) => d.work_date,
    full_name: (d) => d.full_name,
    department: (d) => d.department_name || '',
    check_in: (d) => d.check_in || '',
    late_minutes: (d) => d.late_minutes,
    early_leave_minutes: (d) => d.early_leave_minutes,
    status: (d) => d.status,
  });

  const otSort = useTableSort(report?.rows ?? [], {
    full_name: (r) => r.full_name,
    department: (r) => r.department_name || '',
    ot_normal: (r) => r.ot_normal_hours ?? 0,
    ot_weekend: (r) => r.ot_weekend_hours ?? 0,
    ot_holiday: (r) => r.ot_holiday_hours ?? 0,
    ot_weighted: (r) => r.ot_weighted_hours ?? 0,
  });

  const leaveSort = useTableSort(leaveRows, {
    full_name: (lv) => lv.full_name,
    leave_type: (lv) => lv.leave_type,
    start_date: (lv) => lv.start_date,
    total_days: (lv) => lv.total_days,
    status: (lv) => lv.status,
    reason: (lv) => lv.reason || '',
  });

  const deptSummaryRows = useMemo(() => {
    const map = new Map<
      string,
      {
        department_name: string;
        employee_count: number;
        worked_days: number;
        work_units: number;
        estimated_hours: number;
        late_days: number;
        early_leave_days: number;
        absent_days: number;
        leave_days: number;
        ot_weighted_hours: number;
      }
    >();
    for (const r of report?.rows ?? []) {
      const key = r.department_name || 'Chưa phân phòng';
      const cur = map.get(key) ?? {
        department_name: key,
        employee_count: 0,
        worked_days: 0,
        work_units: 0,
        estimated_hours: 0,
        late_days: 0,
        early_leave_days: 0,
        absent_days: 0,
        leave_days: 0,
        ot_weighted_hours: 0,
      };
      cur.employee_count += 1;
      cur.worked_days += r.worked_days;
      cur.work_units += r.work_units ?? r.worked_days;
      cur.estimated_hours += r.estimated_hours;
      cur.late_days += r.late_days;
      cur.early_leave_days += r.early_leave_days;
      cur.absent_days += r.absent_days ?? 0;
      cur.leave_days += r.leave_days ?? 0;
      cur.ot_weighted_hours += r.ot_weighted_hours ?? 0;
      map.set(key, cur);
    }
    return Array.from(map.values());
  }, [report]);

  const deptSort = useTableSort(deptSummaryRows, {
    department_name: (d) => d.department_name,
    employee_count: (d) => d.employee_count,
    worked_days: (d) => d.worked_days,
    work_units: (d) => d.work_units,
    estimated_hours: (d) => d.estimated_hours,
    late_days: (d) => d.late_days + d.early_leave_days,
    absent_days: (d) => d.absent_days + d.leave_days,
    ot_weighted_hours: (d) => d.ot_weighted_hours,
  });

  const handleCalculateTimesheets = async () => {
    setCalculating(true);
    try {
      let calcFrom = dateFrom;
      let calcTo = dateTo;
      if (tab === 'matrix' && /^\d{4}-\d{2}$/.test(yearMonth)) {
        const [y, m] = yearMonth.split('-').map(Number);
        const lastDay = new Date(y, m, 0).getDate();
        calcFrom = `${yearMonth}-01`;
        calcTo = `${yearMonth}-${String(lastDay).padStart(2, '0')}`;
      }
      const res = await apiFetch<{ updated: number }>('/timesheets/calculate', {
        method: 'POST',
        body: JSON.stringify({
          date_from: calcFrom,
          date_to: calcTo,
          department_id: deptId || null,
          debounce_minutes: 5,
        }),
      });
      pushToast(`Đã tính công theo ca (${res.updated} bản ghi)`, 'success');
      await loadReport();
    } catch (err) {
      pushToast('Tính công thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setCalculating(false);
    }
  };

  const handleExportCsv = async () => {
    try {
      const token = getAccessToken();
      const qs = buildQueryString();
      const res = await fetch(`/api/v1/reports/attendance/export?${qs}`, {
        headers: token ? { Authorization: `Bearer ${token}` } : {},
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const blob = await res.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `bao_cao_cham_cong_${dateFrom}_${dateTo}.csv`;
      a.click();
      URL.revokeObjectURL(url);
      pushToast('Đã xuất file báo cáo CSV', 'success');
    } catch (err) {
      pushToast('Xuất báo cáo thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleExportXlsx = async () => {
    try {
      const token = getAccessToken();
      const mqs = new URLSearchParams({ year_month: yearMonth });
      if (deptId) mqs.set('department_id', deptId);
      if (search.trim()) mqs.set('search', search.trim());
      const res = await fetch(`/api/v1/reports/monthly-matrix/export-xlsx?${mqs}`, {
        headers: token ? { Authorization: `Bearer ${token}` } : {},
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const blob = await res.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `bang_cong_thang_${yearMonth}.xlsx`;
      a.click();
      URL.revokeObjectURL(url);
      pushToast('Đã xuất file Excel (.xlsx) bảng công tháng', 'success');
    } catch (err) {
      pushToast('Xuất Excel thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold flex items-center gap-2">
            <FileSpreadsheet className="h-5 w-5 text-accent" />
            Báo cáo Chấm công
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Tổng hợp công theo kỳ và bảng chấm công chi tiết 31 ngày trong tháng (xuất Excel .xlsx / CSV)
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={handleCalculateTimesheets}
            disabled={calculating}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent text-white text-xs font-semibold hover:opacity-95 disabled:opacity-50"
          >
            <Calculator className={`h-3.5 w-3.5 ${calculating ? 'animate-pulse' : ''}`} /> {calculating ? 'Đang tính...' : 'Tính công theo Ca'}
          </button>
          <button
            onClick={handleExportXlsx}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-emerald-600 text-white text-xs font-semibold hover:opacity-95"
          >
            <Download className="h-3.5 w-3.5" /> Xuất Excel (.xlsx)
          </button>
          <button
            onClick={handleExportCsv}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <Download className="h-3.5 w-3.5" /> Xuất CSV
          </button>
          <button
            onClick={loadReport}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
          </button>
        </div>
      </div>

      {/* Tabs */}
      <div className="flex flex-wrap gap-2 bg-white dark:bg-slate-900 p-2 rounded-xl border border-slate-200 dark:border-slate-800 text-xs">
        <button
          onClick={() => setTab('summary')}
          className={`px-3 py-1.5 rounded-lg font-semibold ${
            tab === 'summary' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          Tổng hợp công &amp; OT
        </button>
        <button
          onClick={() => setTab('by_department')}
          className={`px-3 py-1.5 rounded-lg font-semibold ${
            tab === 'by_department' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          Tổng hợp theo Phòng ban
        </button>
        <button
          onClick={() => setTab('matrix')}
          className={`px-3 py-1.5 rounded-lg font-semibold ${
            tab === 'matrix' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          Ma trận tháng (1..31)
        </button>
        <button
          onClick={() => setTab('daily')}
          className={`px-3 py-1.5 rounded-lg font-semibold ${
            tab === 'daily' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          Chi tiết vào/ra theo ngày
        </button>
        <button
          onClick={() => setTab('violations')}
          className={`px-3 py-1.5 rounded-lg font-semibold ${
            tab === 'violations' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          Vi phạm / Bất thường
        </button>
        <button
          onClick={() => setTab('ot_leaves')}
          className={`px-3 py-1.5 rounded-lg font-semibold ${
            tab === 'ot_leaves' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          Tăng ca &amp; Quỹ phép
        </button>
      </div>

      {/* Bộ lọc */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-2 p-3 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 text-xs">
        {tab !== 'matrix' ? (
          <>
            <div>
              <label className="block text-[11px] text-slate-500 mb-1">Từ ngày</label>
              <input type="date" value={dateFrom} onChange={(e) => setDateFrom(e.target.value)} className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent" />
            </div>
            <div>
              <label className="block text-[11px] text-slate-500 mb-1">Đến ngày</label>
              <input type="date" value={dateTo} onChange={(e) => setDateTo(e.target.value)} className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent" />
            </div>
          </>
        ) : (
          <div className="sm:col-span-2">
            <label className="block text-[11px] text-slate-500 mb-1">Tháng bảng công</label>
            <input type="month" value={yearMonth} onChange={(e) => setYearMonth(e.target.value)} className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
          </div>
        )}
        <div>
          <label className="block text-[11px] text-slate-500 mb-1">Phòng ban</label>
          <select value={deptId} onChange={(e) => setDeptId(e.target.value)} className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900">
            <option value="">Tất cả phòng ban</option>
            {departments.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
          </select>
        </div>
        <div>
          <label className="block text-[11px] text-slate-500 mb-1">Máy chấm công</label>
          <select value={deviceId} onChange={(e) => setDeviceId(e.target.value)} disabled={tab === 'matrix'} className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 disabled:opacity-50">
            <option value="">Tất cả thiết bị</option>
            {devices.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
          </select>
        </div>
        <div>
          <label className="block text-[11px] text-slate-500 mb-1">Tìm nhân viên</label>
          <div className="relative">
            <Search className="h-3.5 w-3.5 text-slate-400 absolute left-2.5 top-2" />
            <input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Tên, Tên MCC, Mã NV..." className="w-full pl-8 pr-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent" />
          </div>
        </div>
        {(tab === 'daily' || tab === 'violations') && (
          <div>
            <label className="block text-[11px] text-slate-500 mb-1">Trạng thái công ngày</label>
            <select value={dailyStatus} onChange={(e) => setDailyStatus(e.target.value)} className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900">
              <option value="">Tất cả trạng thái</option>
              <option value="ok">Đủ công</option>
              <option value="late">Đi muộn / Về sớm</option>
              <option value="missing_out">Thiếu giờ ra</option>
              <option value="absent">Vắng mặt</option>
              <option value="leave">Nghỉ phép</option>
              <option value="holiday">Ngày lễ</option>
            </select>
          </div>
        )}
      </div>

      {tab === 'summary' ? (
        <>
          <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
            <div className="p-3.5 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800">
              <div className="text-[11px] text-slate-500">Tổng nhân viên trong kỳ</div>
              <div className="text-xl font-bold mt-1">{report?.total_employees ?? 0}</div>
            </div>
            <div className="p-3.5 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800">
              <div className="text-[11px] text-slate-500">Tổng ngày công ghi nhận</div>
              <div className="text-xl font-bold mt-1 text-accent">{report?.total_worked_days ?? 0}</div>
            </div>
            <div className="p-3.5 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800">
              <div className="text-[11px] text-slate-500">Tổng giờ làm ước tính</div>
              <div className="text-xl font-bold mt-1 text-emerald-600 dark:text-emerald-400">{report?.total_estimated_hours?.toFixed(1) ?? '0.0'}h</div>
            </div>
            <div className="p-3.5 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800">
              <div className="text-[11px] text-slate-500">Tổng lượt đi muộn / tổng chấm</div>
              <div className="text-xl font-bold mt-1">
                <span className="text-amber-600">{report?.total_late_days ?? 0}</span>
                <span className="text-xs font-normal text-slate-400"> / {report?.total_punches ?? 0} lượt</span>
              </div>
            </div>
          </div>

          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
            <table className="w-full text-left border-collapse text-xs">
              <thead>
                <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                  <th className="p-3 w-12 text-center">STT</th>
                  <SortableTh label="Enroll ID" sortKey="enroll_id" sortState={summarySort.sortState} onSort={summarySort.toggleSort} />
                  <SortableTh label="Nhân viên / Tên MCC" sortKey="full_name" sortState={summarySort.sortState} onSort={summarySort.toggleSort} />
                  <SortableTh label="Phòng ban" sortKey="department" sortState={summarySort.sortState} onSort={summarySort.toggleSort} />
                  <SortableTh label="Ngày công" sortKey="worked_days" sortState={summarySort.sortState} onSort={summarySort.toggleSort} align="right" />
                  <SortableTh label="Công quy đổi" sortKey="work_units" sortState={summarySort.sortState} onSort={summarySort.toggleSort} align="right" />
                  <SortableTh label="Đi muộn / Sớm" sortKey="late_days" sortState={summarySort.sortState} onSort={summarySort.toggleSort} align="right" />
                  <SortableTh label="Vắng / Phép / Thiếu ra" sortKey="absent_days" sortState={summarySort.sortState} onSort={summarySort.toggleSort} align="right" />
                  <SortableTh label="Giờ làm" sortKey="estimated_hours" sortState={summarySort.sortState} onSort={summarySort.toggleSort} align="right" />
                  <SortableTh label="OT (T / CT / Lễ)" sortKey="ot_normal" sortState={summarySort.sortState} onSort={summarySort.toggleSort} align="right" />
                  <SortableTh label="OT quy đổi" sortKey="ot_weighted" sortState={summarySort.sortState} onSort={summarySort.toggleSort} align="right" />
                </tr>
              </thead>
              <tbody>
                {loading ? (
                  <tr><td colSpan={11} className="p-6 text-center text-slate-400">Đang tổng hợp báo cáo...</td></tr>
                ) : !report || report.rows.length === 0 ? (
                  <tr><td colSpan={11} className="p-6 text-center text-slate-400">Không có dữ liệu.</td></tr>
                ) : (
                  summarySort.sortedRows.map((r, idx) => (
                    <tr key={r.employee_id} className="border-b border-slate-100 dark:border-slate-800/70">
                      <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                      <td className="p-3 font-mono font-bold text-accent">#{r.enroll_id}</td>
                      <td className="p-3">
                        <div className="font-semibold">{r.full_name}</div>
                        <div className="text-[11px] text-slate-500"><span className="font-mono">{r.employee_code}</span> · MCC: {r.mcc_name || r.full_name}</div>
                      </td>
                      <td className="p-3">{r.department_name || '—'}</td>
                      <td className="p-3 text-right font-mono font-bold">{r.worked_days}</td>
                      <td className="p-3 text-right font-mono font-bold text-accent">{(r.work_units ?? r.worked_days).toFixed(2)}</td>
                      <td className="p-3 text-right font-mono">
                        <span className="text-amber-600">{r.late_days}</span> / <span className="text-rose-500">{r.early_leave_days}</span>
                      </td>
                      <td className="p-3 text-right font-mono text-slate-600 dark:text-slate-300">
                        {r.absent_days ?? 0} / {r.leave_days ?? 0} / {r.missing_out_days ?? 0}
                      </td>
                      <td className="p-3 text-right font-mono font-semibold text-emerald-600 dark:text-emerald-400">{r.estimated_hours.toFixed(2)}h</td>
                      <td className="p-3 text-right font-mono text-[11px]">
                        {(r.ot_normal_hours ?? 0).toFixed(1)} / {(r.ot_weekend_hours ?? 0).toFixed(1)} / {(r.ot_holiday_hours ?? 0).toFixed(1)}
                      </td>
                      <td className="p-3 text-right font-mono font-bold text-indigo-600 dark:text-indigo-400">{(r.ot_weighted_hours ?? 0).toFixed(2)}h</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        </>
      ) : tab === 'by_department' ? (
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                <th className="p-3 w-12 text-center">STT</th>
                <SortableTh label="Phòng ban" sortKey="department_name" sortState={deptSort.sortState} onSort={deptSort.toggleSort} />
                <SortableTh label="Số NV" sortKey="employee_count" sortState={deptSort.sortState} onSort={deptSort.toggleSort} align="right" />
                <SortableTh label="Tổng ngày công" sortKey="worked_days" sortState={deptSort.sortState} onSort={deptSort.toggleSort} align="right" />
                <SortableTh label="Công quy đổi" sortKey="work_units" sortState={deptSort.sortState} onSort={deptSort.toggleSort} align="right" />
                <SortableTh label="Tổng giờ làm" sortKey="estimated_hours" sortState={deptSort.sortState} onSort={deptSort.toggleSort} align="right" />
                <SortableTh label="Đi muộn / Sớm" sortKey="late_days" sortState={deptSort.sortState} onSort={deptSort.toggleSort} align="right" />
                <SortableTh label="Vắng / Nghỉ phép" sortKey="absent_days" sortState={deptSort.sortState} onSort={deptSort.toggleSort} align="right" />
                <SortableTh label="OT quy đổi (h)" sortKey="ot_weighted_hours" sortState={deptSort.sortState} onSort={deptSort.toggleSort} align="right" />
              </tr>
            </thead>
            <tbody>
              {loading ? (
                <tr><td colSpan={9} className="p-6 text-center text-slate-400">Đang tổng hợp theo phòng ban...</td></tr>
              ) : deptSort.sortedRows.length === 0 ? (
                <tr><td colSpan={9} className="p-6 text-center text-slate-400">Không có dữ liệu.</td></tr>
              ) : (
                deptSort.sortedRows.map((d, idx) => (
                  <tr key={d.department_name} className="border-b border-slate-100 dark:border-slate-800/70">
                    <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                    <td className="p-3 font-semibold">{d.department_name}</td>
                    <td className="p-3 text-right font-mono">{d.employee_count}</td>
                    <td className="p-3 text-right font-mono font-bold">{d.worked_days}</td>
                    <td className="p-3 text-right font-mono font-bold text-accent">{d.work_units.toFixed(2)}</td>
                    <td className="p-3 text-right font-mono text-emerald-600 dark:text-emerald-400">{d.estimated_hours.toFixed(2)}h</td>
                    <td className="p-3 text-right font-mono">
                      <span className="text-amber-600">{d.late_days}</span> / <span className="text-rose-500">{d.early_leave_days}</span>
                    </td>
                    <td className="p-3 text-right font-mono">{d.absent_days} / {d.leave_days}</td>
                    <td className="p-3 text-right font-mono font-bold text-indigo-600 dark:text-indigo-400">{d.ot_weighted_hours.toFixed(2)}h</td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      ) : tab === 'matrix' ? (
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
          <div className="px-4 py-2.5 text-[11px] text-slate-500 border-b border-slate-200 dark:border-slate-800 flex flex-wrap items-center gap-2">
            <span className="font-medium text-slate-600 dark:text-slate-300">Ký hiệu:</span>
            {ATTENDANCE_SYMBOL_LEGEND.map((item) => (
              <span key={item.code} className="inline-flex items-center gap-1">
                <span className={`px-1.5 py-0.5 rounded border font-mono font-bold text-[10px] ${item.badgeClass}`}>
                  {item.code}
                </span>
                <span>= {item.label}</span>
              </span>
            ))}
          </div>
          <table className="w-full text-left border-collapse text-[11px]">
            <thead>
              <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                <th className="p-2 w-10 text-center">STT</th>
                <SortableTh label="Nhân viên / MCC" sortKey="full_name" sortState={matrixSort.sortState} onSort={matrixSort.toggleSort} className="p-2 sticky left-0 bg-slate-50 dark:bg-slate-900" />
                {Array.from({ length: matrix?.days_in_month || 31 }, (_, i) => (
                  <th key={i} className="p-1.5 text-center font-mono">{i + 1}</th>
                ))}
                <SortableTh label="Tổng công" sortKey="total_work_units" sortState={matrixSort.sortState} onSort={matrixSort.toggleSort} align="right" className="p-2" />
                <SortableTh label="OT(h)" sortKey="total_ot_hours" sortState={matrixSort.sortState} onSort={matrixSort.toggleSort} align="right" className="p-2" />
              </tr>
            </thead>
            <tbody>
              {!matrix || matrix.rows.length === 0 ? (
                <tr><td colSpan={35} className="p-6 text-center text-slate-400">Chưa có dữ liệu bảng công tháng. Hãy vào Chấm công &amp; Ca → Bảng công ngày → bấm "Tính công theo Ca".</td></tr>
              ) : (
                matrixSort.sortedRows.map((r, idx) => (
                  <tr key={r.employee_id} className="border-b border-slate-100 dark:border-slate-800/70">
                    <td className="p-2 text-center font-mono text-slate-400">{idx + 1}</td>
                    <td className="p-2 sticky left-0 bg-white dark:bg-slate-900 whitespace-nowrap">
                      <div className="font-semibold">{r.full_name}</div>
                      <div className="text-[10px] text-slate-400">{r.employee_code} · {r.mcc_name || r.full_name}</div>
                    </td>
                    {r.days.map((sym, dayIdx) => (
                      <td key={dayIdx} className={`p-1 text-center font-mono ${getAttendanceSymbolCellClass(sym)}`}>
                        {sym || '·'}
                      </td>
                    ))}
                    <td className="p-2 text-right font-mono font-bold text-accent">{r.total_work_units.toFixed(1)}</td>
                    <td className="p-2 text-right font-mono text-emerald-600">{r.total_ot_hours.toFixed(1)}</td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      ) : tab === 'daily' ? (
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                <th className="p-3 w-12 text-center">STT</th>
                <SortableTh label="Ngày" sortKey="work_date" sortState={dailySort.sortState} onSort={dailySort.toggleSort} />
                <SortableTh label="Nhân viên" sortKey="full_name" sortState={dailySort.sortState} onSort={dailySort.toggleSort} />
                <SortableTh label="Phòng ban" sortKey="department" sortState={dailySort.sortState} onSort={dailySort.toggleSort} />
                <SortableTh label="Ca" sortKey="shift_name" sortState={dailySort.sortState} onSort={dailySort.toggleSort} />
                <SortableTh label="Giờ vào" sortKey="check_in" sortState={dailySort.sortState} onSort={dailySort.toggleSort} />
                <SortableTh label="Giờ ra" sortKey="check_out" sortState={dailySort.sortState} onSort={dailySort.toggleSort} />
                <SortableTh label="Công" sortKey="work_units" sortState={dailySort.sortState} onSort={dailySort.toggleSort} align="right" />
                <SortableTh label="Trễ / Sớm (p)" sortKey="late_minutes" sortState={dailySort.sortState} onSort={dailySort.toggleSort} align="right" />
                <SortableTh label="OT (p)" sortKey="ot_minutes" sortState={dailySort.sortState} onSort={dailySort.toggleSort} align="right" />
                <SortableTh label="Ký hiệu" sortKey="symbol" sortState={dailySort.sortState} onSort={dailySort.toggleSort} />
              </tr>
            </thead>
            <tbody>
              {dailyRows.length === 0 ? (
                <tr>
                  <td colSpan={11} className="p-6 text-center text-slate-400">
                    <div>Chưa có bảng công ngày trong kỳ này (dữ liệu chỉ hiển thị sau khi đã tính công theo ca).</div>
                    <button
                      onClick={handleCalculateTimesheets}
                      disabled={calculating}
                      className="mt-2 inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent text-white text-xs font-semibold hover:opacity-95 disabled:opacity-50"
                    >
                      <Calculator className="h-3.5 w-3.5" /> {calculating ? 'Đang tính công...' : 'Tính công theo Ca cho kỳ này'}
                    </button>
                  </td>
                </tr>
              ) : (
                dailySort.sortedRows.map((d, idx) => (
                  <tr key={d.id} className="border-b border-slate-100 dark:border-slate-800/70">
                    <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                    <td className="p-3 font-mono whitespace-nowrap">{d.work_date}</td>
                    <td className="p-3"><span className="font-semibold">{d.full_name}</span> <span className="text-[11px] text-slate-400 font-mono">({d.employee_code})</span></td>
                    <td className="p-3">{d.department_name || '—'}</td>
                    <td className="p-3">{d.shift_name || '—'}</td>
                    <td className="p-3 font-mono">{d.check_in || '—'}</td>
                    <td className="p-3 font-mono">{d.check_out || '—'}</td>
                    <td className="p-3 text-right font-mono font-bold text-accent">{d.work_units.toFixed(2)}</td>
                    <td className="p-3 text-right font-mono"><span className="text-amber-600">{d.late_minutes}</span> / <span className="text-rose-500">{d.early_leave_minutes}</span></td>
                    <td className="p-3 text-right font-mono text-indigo-600">{d.ot_normal_minutes + d.ot_weekend_minutes + d.ot_holiday_minutes}</td>
                    <td className="p-3">
                      <span className={`inline-block px-2 py-0.5 rounded border font-mono font-bold text-[11px] ${getAttendanceSymbolBadgeClass(d.symbol)}`}>
                        {d.symbol}
                      </span>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      ) : tab === 'violations' ? (
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
          <div className="p-3 border-b border-slate-200 dark:border-slate-800 text-xs font-semibold text-amber-700 dark:text-amber-300">
            Danh sách ngày công có vi phạm / bất thường (Đi muộn, Về sớm, Thiếu giờ ra, Vắng không phép)
          </div>
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                <th className="p-3 w-12 text-center">STT</th>
                <SortableTh label="Ngày" sortKey="work_date" sortState={violSort.sortState} onSort={violSort.toggleSort} />
                <SortableTh label="Nhân viên" sortKey="full_name" sortState={violSort.sortState} onSort={violSort.toggleSort} />
                <SortableTh label="Phòng ban" sortKey="department" sortState={violSort.sortState} onSort={violSort.toggleSort} />
                <SortableTh label="Vào / Ra" sortKey="check_in" sortState={violSort.sortState} onSort={violSort.toggleSort} />
                <SortableTh label="Đi muộn (p)" sortKey="late_minutes" sortState={violSort.sortState} onSort={violSort.toggleSort} align="right" />
                <SortableTh label="Về sớm (p)" sortKey="early_leave_minutes" sortState={violSort.sortState} onSort={violSort.toggleSort} align="right" />
                <SortableTh label="Trạng thái" sortKey="status" sortState={violSort.sortState} onSort={violSort.toggleSort} />
              </tr>
            </thead>
            <tbody>
              {violSort.sortedRows.length === 0 ? (
                <tr><td colSpan={8} className="p-6 text-center text-slate-400">Không có vi phạm hoặc bất thường nào trong kỳ.</td></tr>
              ) : (
                violSort.sortedRows.map((d, idx) => (
                  <tr key={d.id} className="border-b border-slate-100 dark:border-slate-800/70">
                    <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                    <td className="p-3 font-mono">{d.work_date}</td>
                    <td className="p-3"><span className="font-semibold">{d.full_name}</span> <span className="text-[11px] text-slate-400 font-mono">({d.employee_code})</span></td>
                    <td className="p-3">{d.department_name || '—'}</td>
                    <td className="p-3 font-mono">{d.check_in || '—'} → {d.check_out || '—'}</td>
                    <td className="p-3 text-right font-mono text-amber-600">{d.late_minutes}</td>
                    <td className="p-3 text-right font-mono text-rose-500">{d.early_leave_minutes}</td>
                    <td className="p-3 font-mono uppercase text-[11px]">{d.status}</td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      ) : (
        <div className="space-y-4">
          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
            <div className="p-3 border-b border-slate-200 dark:border-slate-800 text-xs font-bold">
              Tổng hợp Tăng ca (OT) theo nhân viên
            </div>
            <table className="w-full text-left border-collapse text-xs">
              <thead>
                <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                  <th className="p-3 w-12 text-center">STT</th>
                  <SortableTh label="Nhân viên" sortKey="full_name" sortState={otSort.sortState} onSort={otSort.toggleSort} />
                  <SortableTh label="Phòng ban" sortKey="department" sortState={otSort.sortState} onSort={otSort.toggleSort} />
                  <SortableTh label="OT thường (h)" sortKey="ot_normal" sortState={otSort.sortState} onSort={otSort.toggleSort} align="right" />
                  <SortableTh label="OT cuối tuần (h)" sortKey="ot_weekend" sortState={otSort.sortState} onSort={otSort.toggleSort} align="right" />
                  <SortableTh label="OT lễ (h)" sortKey="ot_holiday" sortState={otSort.sortState} onSort={otSort.toggleSort} align="right" />
                  <SortableTh label="OT quy đổi (h)" sortKey="ot_weighted" sortState={otSort.sortState} onSort={otSort.toggleSort} align="right" />
                </tr>
              </thead>
              <tbody>
                {!report || report.rows.length === 0 ? (
                  <tr><td colSpan={7} className="p-6 text-center text-slate-400">Không có dữ liệu OT.</td></tr>
                ) : (
                  otSort.sortedRows.map((r, idx) => (
                    <tr key={r.employee_id} className="border-b border-slate-100 dark:border-slate-800/70">
                      <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                      <td className="p-3"><span className="font-semibold">{r.full_name}</span> <span className="text-[11px] text-slate-400 font-mono">({r.employee_code})</span></td>
                      <td className="p-3">{r.department_name || '—'}</td>
                      <td className="p-3 text-right font-mono">{(r.ot_normal_hours ?? 0).toFixed(2)}</td>
                      <td className="p-3 text-right font-mono">{(r.ot_weekend_hours ?? 0).toFixed(2)}</td>
                      <td className="p-3 text-right font-mono">{(r.ot_holiday_hours ?? 0).toFixed(2)}</td>
                      <td className="p-3 text-right font-mono font-bold text-indigo-600">{(r.ot_weighted_hours ?? 0).toFixed(2)}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
            <div className="p-3 border-b border-slate-200 dark:border-slate-800 text-xs font-bold">
              Đơn Nghỉ phép / Tăng ca / Công tác ({leaveRows.length} đơn)
            </div>
            <table className="w-full text-left border-collapse text-xs">
              <thead>
                <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                  <th className="p-3 w-12 text-center">STT</th>
                  <SortableTh label="Nhân viên" sortKey="full_name" sortState={leaveSort.sortState} onSort={leaveSort.toggleSort} />
                  <SortableTh label="Loại đơn" sortKey="leave_type" sortState={leaveSort.sortState} onSort={leaveSort.toggleSort} />
                  <SortableTh label="Từ ngày → Đến ngày" sortKey="start_date" sortState={leaveSort.sortState} onSort={leaveSort.toggleSort} />
                  <SortableTh label="Số ngày" sortKey="total_days" sortState={leaveSort.sortState} onSort={leaveSort.toggleSort} align="right" />
                  <SortableTh label="Trạng thái" sortKey="status" sortState={leaveSort.sortState} onSort={leaveSort.toggleSort} />
                  <SortableTh label="Lý do" sortKey="reason" sortState={leaveSort.sortState} onSort={leaveSort.toggleSort} />
                </tr>
              </thead>
              <tbody>
                {leaveRows.length === 0 ? (
                  <tr><td colSpan={7} className="p-6 text-center text-slate-400">Chưa có đơn từ nào.</td></tr>
                ) : (
                  leaveSort.sortedRows.map((lv, idx) => (
                    <tr key={lv.id} className="border-b border-slate-100 dark:border-slate-800/70">
                      <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                      <td className="p-3"><span className="font-semibold">{lv.full_name}</span> <span className="text-[11px] text-slate-400 font-mono">({lv.employee_code})</span></td>
                      <td className="p-3 font-mono">{lv.leave_type}</td>
                      <td className="p-3 font-mono">{lv.start_date} → {lv.end_date}</td>
                      <td className="p-3 text-right font-mono font-bold">{lv.total_days}</td>
                      <td className="p-3 uppercase font-semibold text-[11px]">{lv.status}</td>
                      <td className="p-3 text-slate-500">{lv.reason || '—'}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
};
