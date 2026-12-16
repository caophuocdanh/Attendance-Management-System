import React, { useCallback, useEffect, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  Building2,
  CalendarClock,
  ChevronRight,
  Clock,
  Cpu,
  DatabaseBackup,
  Download,
  FileSpreadsheet,
  RefreshCw,
  Users,
  Wifi,
  WifiOff,
} from 'lucide-react';
import { apiFetch } from '../../lib/api';
import { formatDateTimeVN } from '../../lib/dateTime';
import { useToast } from '../../app/ToastProvider';
import { NavKey } from '../../layouts/ThreeColumnLayout';
import { DeviceItem } from '../devices/DevicesPage';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';

interface DailyPunchStat {
  date: string;
  punch_count: number;
  unique_employees: number;
}

interface DepartmentStat {
  department_name: string;
  employee_count: number;
  punched_today: number;
}

interface RecentPunchRow {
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
}

interface DashboardDeviceStat {
  id: string;
  name: string;
  ip_address: string;
  status: string;
  last_sync_at?: string | null;
}

interface DashboardSummary {
  total_employees: number;
  total_departments: number;
  devices_total: number;
  devices_online: number;
  devices_offline: number;
  punches_today: number;
  employees_punched_today: number;
  total_raw_logs: number;
  total_backups: number;
  late_today?: number;
  pending_leaves?: number;
  unassigned_shift_employees?: number;
  devices?: DashboardDeviceStat[];
  daily_punch_trend: DailyPunchStat[];
  department_stats: DepartmentStat[];
  recent_punches: RecentPunchRow[];
}

export const DashboardPage: React.FC<{ onNavigate: (nav: NavKey) => void }> = ({ onNavigate }) => {
  const { pushToast } = useToast();
  const [data, setData] = useState<DashboardSummary | null>(null);
  const [loading, setLoading] = useState(true);
  const [pullingEmployees, setPullingEmployees] = useState(false);
  const [pullingLogs, setPullingLogs] = useState(false);

  const loadSummary = useCallback(async () => {
    setLoading(true);
    try {
      const res = await apiFetch<DashboardSummary>('/dashboard/summary');
      setData(res);
    } catch (err) {
      pushToast('Không tải được dữ liệu Tổng quan', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [pushToast]);

  useEffect(() => {
    loadSummary();
  }, [loadSummary]);

  const {
    sortedRows: sortedRecentPunches,
    sortState,
    toggleSort,
  } = useTableSort(data?.recent_punches ?? [], {
    punch_time: (r) => r.punch_time,
    enroll_id: (r) => r.enroll_id,
    full_name: (r) => r.full_name || '',
    department: (r) => r.department_name || '',
    device: (r) => r.device_name || r.device_id,
  });

  const handlePullAllEmployees = async () => {
    setPullingEmployees(true);
    try {
      const devices = await apiFetch<DeviceItem[]>('/devices');
      const active = devices.filter((d) => d.is_active);
      if (active.length === 0) {
        pushToast('Chưa có máy chấm công nào đang kích hoạt', 'warning');
        return;
      }
      let totalAdded = 0;
      let totalSkipped = 0;
      let okDevices = 0;
      let failDevices = 0;
      for (const dev of active) {
        try {
          const res = await apiFetch<{ added?: number; updated?: number; skipped?: number }>(
            `/devices/${dev.id}/sync-employees`,
            {
              method: 'POST',
              body: JSON.stringify({ direction: 'pull', conflict: 'skip' }),
            }
          );
          totalAdded += res.added ?? 0;
          totalSkipped += res.skipped ?? 0;
          okDevices += 1;
        } catch {
          failDevices += 1;
        }
      }
      pushToast(
        `Đã tải nhân viên từ ${okDevices}/${active.length} máy`,
        failDevices > 0 && okDevices === 0 ? 'error' : 'success',
        `Thêm mới: ${totalAdded}, Đã có/Bỏ qua: ${totalSkipped}${failDevices > 0 ? `, Lỗi: ${failDevices} máy` : ''}`
      );
      await loadSummary();
    } catch (err) {
      pushToast('Tải nhân viên thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setPullingEmployees(false);
    }
  };

  const handlePullAllLogs = async () => {
    setPullingLogs(true);
    try {
      const res = await apiFetch<{ message?: string }>('/devices/pull-all-logs', { method: 'POST' });
      pushToast(res?.message || 'Đã bắt đầu tải công lần lượt từng máy chấm công', 'info');
      setTimeout(() => {
        loadSummary();
      }, 2500);
    } catch (err) {
      pushToast('Tải chấm công thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setPullingLogs(false);
    }
  };

  const maxTrend = Math.max(1, ...(data?.daily_punch_trend.map((d) => d.punch_count) || [1]));

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold">Tổng quan Hệ thống Chấm công</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Theo dõi nhanh nhân sự, trạng thái máy chấm công, lượt chấm công trong ngày và bản sao lưu
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={() => onNavigate('reports')}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent text-white text-xs font-semibold hover:opacity-95"
          >
            <FileSpreadsheet className="h-3.5 w-3.5" /> Xem Báo cáo công
          </button>
          <button
            onClick={loadSummary}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} /> Làm mới
          </button>
        </div>
      </div>

      {/* Quy trình nhanh: Tải nhân viên > Tải chấm công > Xuất báo cáo */}
      <div className="p-4 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 space-y-3">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-bold">Quy trình nhanh</h3>
          <span className="text-[11px] text-slate-400">Thực hiện lần lượt từ trái sang phải</span>
        </div>
        <div className="flex flex-col lg:flex-row items-stretch lg:items-center gap-2">
          <div className="flex-1 p-3 rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-800/40 flex flex-col justify-between gap-2.5">
            <div>
              <div className="text-[11px] font-semibold text-accent">Bước 1 · Tải nhân viên</div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400">
                Kéo danh sách nhân viên mới từ tất cả MCC
              </div>
            </div>
            <button
              onClick={handlePullAllEmployees}
              disabled={pullingEmployees}
              className="w-full inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent text-white text-xs font-semibold hover:opacity-95 disabled:opacity-60"
            >
              <Users className={`h-3.5 w-3.5 ${pullingEmployees ? 'animate-pulse' : ''}`} />
              {pullingEmployees ? 'Đang tải...' : 'Tải tất cả nhân viên'}
            </button>
          </div>

          <ChevronRight className="h-4 w-4 text-slate-400 hidden lg:block shrink-0" />

          <div className="flex-1 p-3 rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-800/40 flex flex-col justify-between gap-2.5">
            <div>
              <div className="text-[11px] font-semibold text-sky-600 dark:text-sky-400">Bước 2 · Tải chấm công</div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400">
                Đồng bộ dữ liệu quẹt thẻ/vân tay về hệ thống
              </div>
            </div>
            <button
              onClick={handlePullAllLogs}
              disabled={pullingLogs}
              className="w-full inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-lg bg-sky-600 text-white text-xs font-semibold hover:opacity-95 disabled:opacity-60"
            >
              <Download className={`h-3.5 w-3.5 ${pullingLogs ? 'animate-bounce' : ''}`} />
              {pullingLogs ? 'Đang gửi...' : 'Tải tất cả công'}
            </button>
          </div>

          <ChevronRight className="h-4 w-4 text-slate-400 hidden lg:block shrink-0" />

          <div className="flex-1 p-3 rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-800/40 flex flex-col justify-between gap-2.5">
            <div>
              <div className="text-[11px] font-semibold text-emerald-600 dark:text-emerald-400">Bước 3 · Xuất báo cáo</div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400">
                Tổng hợp bảng công &amp; xuất Excel (.xlsx / CSV)
              </div>
            </div>
            <button
              onClick={() => onNavigate('reports')}
              className="w-full inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-lg bg-emerald-600 text-white text-xs font-semibold hover:opacity-95"
            >
              <FileSpreadsheet className="h-3.5 w-3.5" />
              Mở trang báo cáo
            </button>
          </div>
        </div>
      </div>

      {/* Cảnh báo nhanh cần xử lý */}
      {data && ((data.devices_offline ?? 0) > 0 || (data.pending_leaves ?? 0) > 0 || (data.unassigned_shift_employees ?? 0) > 0) && (
        <div className="flex flex-wrap items-center gap-2 p-3 rounded-xl bg-amber-50/80 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-800/60 text-xs">
          <span className="inline-flex items-center gap-1.5 font-bold text-amber-800 dark:text-amber-300 mr-1">
            <AlertTriangle className="h-4 w-4" /> Cần chú ý:
          </span>
          {data.devices_offline > 0 && (
            <button
              onClick={() => onNavigate('devices')}
              className="px-2.5 py-1 rounded-lg bg-white dark:bg-slate-900 border border-rose-200 dark:border-rose-800 text-rose-700 dark:text-rose-300 font-medium hover:bg-rose-50 dark:hover:bg-rose-950/40"
            >
              {data.devices_offline} máy chấm công Offline →
            </button>
          )}
          {(data.pending_leaves ?? 0) > 0 && (
            <button
              onClick={() => onNavigate('attendance')}
              className="px-2.5 py-1 rounded-lg bg-white dark:bg-slate-900 border border-amber-200 dark:border-amber-800 text-amber-800 dark:text-amber-300 font-medium hover:bg-amber-100/60 dark:hover:bg-amber-950/50"
            >
              {data.pending_leaves} đơn nghỉ phép chờ duyệt →
            </button>
          )}
          {(data.unassigned_shift_employees ?? 0) > 0 && (
            <button
              onClick={() => onNavigate('employees')}
              className="px-2.5 py-1 rounded-lg bg-white dark:bg-slate-900 border border-indigo-200 dark:border-indigo-800 text-indigo-700 dark:text-indigo-300 font-medium hover:bg-indigo-50 dark:hover:bg-indigo-950/40"
            >
              {data.unassigned_shift_employees} nhân viên chưa gán ca mặc định →
            </button>
          )}
        </div>
      )}

      {/* 4 KPI Cards */}
      <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-3">
        <button
          onClick={() => onNavigate('employees')}
          className="text-left p-4 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 hover:border-accent/60 transition"
        >
          <div className="flex items-center justify-between text-xs text-slate-500 mb-1">
            <span>Tỷ lệ đi làm hôm nay</span>
            <Users className="h-4 w-4 text-accent" />
          </div>
          <div className="flex items-baseline gap-2">
            <span className="text-2xl font-bold">
              {data && data.total_employees > 0
                ? `${Math.round((data.employees_punched_today / data.total_employees) * 100)}%`
                : '0%'}
            </span>
            <span className="text-xs font-mono text-slate-500">
              ({data?.employees_punched_today ?? 0}/{data?.total_employees ?? 0} NV)
            </span>
          </div>
          <div className="w-full h-1.5 rounded-full bg-slate-100 dark:bg-slate-800 overflow-hidden mt-2">
            <div
              className="h-full bg-accent rounded-full transition-all"
              style={{
                width: `${
                  data && data.total_employees > 0
                    ? Math.min(100, Math.round((data.employees_punched_today / data.total_employees) * 100))
                    : 0
                }%`,
              }}
            />
          </div>
          <div className="text-[11px] text-slate-400 mt-1.5">
            {data ? `${Math.max(0, data.total_employees - data.employees_punched_today)} NV chưa chấm · ${data.total_departments} PB` : 'Đang tải'}
          </div>
        </button>

        <button
          onClick={() => onNavigate('attendance')}
          className="text-left p-4 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 hover:border-accent/60 transition"
        >
          <div className="flex items-center justify-between text-xs text-slate-500 mb-1">
            <span>Chấm công &amp; Đi muộn hôm nay</span>
            <Clock className="h-4 w-4 text-sky-500" />
          </div>
          <div className="flex items-baseline gap-2">
            <span className="text-2xl font-bold">{data?.punches_today ?? '—'}</span>
            <span className="text-xs text-slate-500">lượt chấm</span>
          </div>
          <div className="text-[11px] mt-1.5 flex items-center gap-2">
            <span className={`font-semibold ${(data?.late_today ?? 0) > 0 ? 'text-amber-600 dark:text-amber-400' : 'text-emerald-600 dark:text-emerald-400'}`}>
              Đi muộn: {data?.late_today ?? 0} NV
            </span>
            <span className="text-slate-300 dark:text-slate-700">|</span>
            <span className="text-slate-500">Chờ duyệt: {data?.pending_leaves ?? 0} đơn</span>
          </div>
        </button>

        <button
          onClick={() => onNavigate('devices')}
          className="text-left p-4 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 hover:border-accent/60 transition"
        >
          <div className="flex items-center justify-between text-xs text-slate-500 mb-1">
            <span>Máy chấm công Online</span>
            <Cpu className="h-4 w-4 text-emerald-500" />
          </div>
          <div className="text-2xl font-bold">
            {data ? `${data.devices_online} / ${data.devices_total}` : '—'}
          </div>
          <div className={`text-[11px] mt-1.5 font-medium ${(data?.devices_offline ?? 0) > 0 ? 'text-rose-600 dark:text-rose-400' : 'text-emerald-600 dark:text-emerald-400'}`}>
            {data
              ? data.devices_offline > 0
                ? `${data.devices_offline} thiết bị đang offline`
                : 'Tất cả thiết bị đang trực tuyến'
              : 'Đang kiểm tra'}
          </div>
        </button>

        <button
          onClick={() => onNavigate('backups')}
          className="text-left p-4 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 hover:border-accent/60 transition"
        >
          <div className="flex items-center justify-between text-xs text-slate-500 mb-1">
            <span>Bản sao lưu &amp; Dữ liệu</span>
            <DatabaseBackup className="h-4 w-4 text-amber-500" />
          </div>
          <div className="text-2xl font-bold">{data?.total_backups ?? '—'}</div>
          <div className="text-[11px] text-slate-400 mt-1.5">
            Tổng {data?.total_raw_logs?.toLocaleString('vi-VN') ?? 0} lượt chấm lưu trữ
          </div>
        </button>
      </div>

      {/* Biểu đồ 7 ngày + Thống kê phòng ban + Trạng thái MCC */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <div className="p-4 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800">
          <div className="flex items-center justify-between mb-3">
            <h3 className="text-sm font-bold flex items-center gap-1.5">
              <Activity className="h-4 w-4 text-accent" /> Xu hướng 7 ngày gần nhất
            </h3>
            <span className="text-[10px] text-slate-400">Lượt / Số NV</span>
          </div>
          {!data || data.daily_punch_trend.length === 0 ? (
            <div className="text-xs text-slate-400 py-8 text-center">Chưa có dữ liệu</div>
          ) : (
            <div className="grid grid-cols-7 gap-2 items-end h-44 pt-4">
              {data.daily_punch_trend.map((d, i) => {
                const hPct = Math.max(8, Math.round((d.punch_count / maxTrend) * 100));
                const isToday = i === data.daily_punch_trend.length - 1;
                return (
                  <div key={d.date} className="flex flex-col items-center justify-end h-full gap-1">
                    <span className={`text-[10px] font-mono ${isToday ? 'font-bold text-accent' : 'text-slate-500'}`}>
                      {d.punch_count}
                    </span>
                    <div className="w-full max-w-[30px] bg-slate-100 dark:bg-slate-800 rounded-t-md h-24 flex items-end overflow-hidden">
                      <div
                        className={`w-full rounded-t-md transition-all ${isToday ? 'bg-emerald-500' : 'bg-accent'}`}
                        style={{ height: `${hPct}%` }}
                        title={`${d.date}: ${d.punch_count} lượt (${d.unique_employees} NV)`}
                      />
                    </div>
                    <span className="text-[9px] font-mono text-slate-400">{d.unique_employees}nv</span>
                    <span className={`text-[10px] font-mono ${isToday ? 'font-bold text-slate-700 dark:text-slate-200' : 'text-slate-400'}`}>
                      {d.date.slice(5)}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="p-4 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800">
          <div className="flex items-center justify-between mb-3">
            <h3 className="text-sm font-bold flex items-center gap-1.5">
              <Building2 className="h-4 w-4 text-accent" /> Hôm nay theo Phòng ban
            </h3>
            <button
              onClick={() => onNavigate('departments')}
              className="text-xs text-accent hover:underline"
            >
              Quản lý PB
            </button>
          </div>
          <div className="space-y-2.5 max-h-44 overflow-y-auto thin-scroll pr-1">
            {!data || data.department_stats.length === 0 ? (
              <div className="text-xs text-slate-400 py-6 text-center">Chưa có dữ liệu phòng ban</div>
            ) : (
              data.department_stats.map((dept) => {
                const pct =
                  dept.employee_count > 0
                    ? Math.min(100, Math.round((dept.punched_today / dept.employee_count) * 100))
                    : 0;
                return (
                  <div key={dept.department_name} className="space-y-1 text-xs">
                    <div className="flex justify-between">
                      <span className="font-medium truncate pr-2">{dept.department_name}</span>
                      <span className="font-mono text-slate-500 shrink-0">
                        {dept.punched_today}/{dept.employee_count} NV ({pct}%)
                      </span>
                    </div>
                    <div className="w-full h-1.5 rounded-full bg-slate-100 dark:bg-slate-800 overflow-hidden">
                      <div className="h-full bg-emerald-500 rounded-full" style={{ width: `${pct}%` }} />
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>

        <div className="p-4 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800">
          <div className="flex items-center justify-between mb-3">
            <h3 className="text-sm font-bold flex items-center gap-1.5">
              <Cpu className="h-4 w-4 text-accent" /> Trạng thái Máy chấm công
            </h3>
            <button
              onClick={() => onNavigate('devices')}
              className="text-xs text-accent hover:underline"
            >
              Chi tiết →
            </button>
          </div>
          <div className="space-y-2 max-h-44 overflow-y-auto thin-scroll pr-1">
            {!data || !data.devices || data.devices.length === 0 ? (
              <div className="text-xs text-slate-400 py-6 text-center">Chưa có máy chấm công nào</div>
            ) : (
              data.devices.map((dev) => {
                const isOnline = dev.status === 'online';
                return (
                  <div
                    key={dev.id}
                    className="flex items-center justify-between gap-2 p-2 rounded-lg border border-slate-100 dark:border-slate-800 text-xs"
                  >
                    <div className="min-w-0">
                      <div className="font-semibold truncate">{dev.name}</div>
                      <div className="text-[10px] font-mono text-slate-400">
                        {dev.ip_address} {dev.last_sync_at ? `· ${formatDateTimeVN(dev.last_sync_at)}` : ''}
                      </div>
                    </div>
                    <span
                      className={`shrink-0 inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-semibold ${
                        isOnline
                          ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-400'
                          : 'bg-rose-100 text-rose-700 dark:bg-rose-950/50 dark:text-rose-400'
                      }`}
                    >
                      {isOnline ? <Wifi className="h-2.5 w-2.5" /> : <WifiOff className="h-2.5 w-2.5" />}
                      {isOnline ? 'Online' : 'Offline'}
                    </span>
                  </div>
                );
              })
            )}
          </div>
        </div>
      </div>

      {/* 10 lượt chấm công gần nhất */}
      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
        <div className="flex items-center justify-between px-4 py-3 border-b border-slate-200 dark:border-slate-800">
          <h3 className="text-sm font-bold">10 lượt chấm công mới nhất</h3>
          <button
            onClick={() => onNavigate('attendance')}
            className="text-xs text-accent hover:underline"
          >
            Xem tất cả →
          </button>
        </div>
        <table className="w-full text-left border-collapse text-xs">
          <thead>
            <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
              <th className="p-3 w-12 text-center">STT</th>
              <SortableTh label="Thời gian" sortKey="punch_time" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Enroll ID" sortKey="enroll_id" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Nhân viên / Tên MCC" sortKey="full_name" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Phòng ban" sortKey="department" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Máy chấm công" sortKey="device" sortState={sortState} onSort={toggleSort} />
            </tr>
          </thead>
          <tbody>
            {!data || data.recent_punches.length === 0 ? (
              <tr>
                <td colSpan={6} className="p-6 text-center text-slate-400">
                  Chưa có lượt chấm công nào. Hãy đồng bộ từ mục Máy chấm công.
                </td>
              </tr>
            ) : (
              sortedRecentPunches.map((r, idx) => (
                <tr key={r.id} className="border-b border-slate-100 dark:border-slate-800/70">
                  <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                  <td className="p-3 font-mono flex items-center gap-1.5">
                    <CalendarClock className="h-3.5 w-3.5 text-accent" />
                    {formatDateTimeVN(r.punch_time)}
                  </td>
                  <td className="p-3 font-mono font-bold text-accent">#{r.enroll_id}</td>
                  <td className="p-3">
                    {r.full_name ? (
                      <div>
                        <div className="font-semibold">{r.full_name}</div>
                        <div className="text-[11px] text-slate-500">
                          {r.employee_code} · MCC: {r.mcc_name || r.full_name}
                        </div>
                      </div>
                    ) : (
                      <span className="text-amber-600 dark:text-amber-400">Chưa gán hồ sơ NV</span>
                    )}
                  </td>
                  <td className="p-3">{r.department_name || '—'}</td>
                  <td className="p-3">{r.device_name || r.device_id}</td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
};
