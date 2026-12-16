import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  Archive,
  CalendarClock,
  Clock,
  DatabaseBackup,
  Download,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  ShieldCheck,
  Trash2,
  Upload,
  UploadCloud,
} from 'lucide-react';
import { apiFetch, getAccessToken, UserProfile } from '../../lib/api';
import { formatDateTimeVN } from '../../lib/dateTime';
import { useToast } from '../../app/ToastProvider';
import { DeviceItem } from '../devices/DevicesPage';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';

interface BackupRecord {
  id: string;
  backup_type: string;
  device_id?: string | null;
  file_name: string;
  file_path: string;
  file_size_bytes: number;
  created_by?: string | null;
  created_at: string;
}

interface AutomationSchedule {
  pull_enabled: boolean;
  pull_interval_minutes: number;
  backup_enabled: boolean;
  backup_frequency: 'daily' | 'weekly';
  backup_time_hhmm: string;
  backup_weekday: number;
  backup_include_attlog: boolean;
  backup_include_user_finger: boolean;
  backup_include_db: boolean;
  retention_count: number;
  last_pull_at?: string | null;
  last_backup_at?: string | null;
}

interface InspectZipResult {
  temp_upload_id: string;
  file_name: string;
  users_count: number;
  fingers_count: number;
  attlog_files: string[];
  user_finger_files: string[];
  has_db: boolean;
}

const WEEKDAYS = [
  { val: 0, label: 'Thứ 2' },
  { val: 1, label: 'Thứ 3' },
  { val: 2, label: 'Thứ 4' },
  { val: 3, label: 'Thứ 5' },
  { val: 4, label: 'Thứ 6' },
  { val: 5, label: 'Thứ 7' },
  { val: 6, label: 'Chủ nhật' },
];

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export const BackupsPage: React.FC<{ user: UserProfile }> = ({ user }) => {
  const { pushToast } = useToast();
  const fileInputRef = useRef<HTMLInputElement>(null);

  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [devices, setDevices] = useState<DeviceItem[]>([]);
  const [loading, setLoading] = useState(true);

  const [schedule, setSchedule] = useState<AutomationSchedule>({
    pull_enabled: false,
    pull_interval_minutes: 30,
    backup_enabled: false,
    backup_frequency: 'daily',
    backup_time_hhmm: '23:30',
    backup_weekday: 6,
    backup_include_attlog: true,
    backup_include_user_finger: true,
    backup_include_db: true,
    retention_count: 10,
  });
  const [savingSchedule, setSavingSchedule] = useState(false);

  // Modal tạo backup.zip thủ công
  const [createOpen, setCreateOpen] = useState(false);
  const [createDeviceId, setCreateDeviceId] = useState<string>('');
  const [incAttlog, setIncAttlog] = useState(true);
  const [incUserFinger, setIncUserFinger] = useState(true);
  const [incDb, setIncDb] = useState(true);
  const [creatingBackup, setCreatingBackup] = useState(false);

  // Modal Đồng bộ ngược 2 giai đoạn lên MCC đích
  const [reverseTarget, setReverseTarget] = useState<{
    backup_id?: string;
    inspect?: InspectZipResult;
    label: string;
  } | null>(null);
  const [targetDeviceId, setTargetDeviceId] = useState('');
  const [conflictMode, setConflictMode] = useState<'skip' | 'overwrite'>('skip');
  const [startingReverse, setStartingReverse] = useState(false);
  const [uploadingZip, setUploadingZip] = useState(false);

  // Modal xác nhận 2 bước
  const [confirmAction, setConfirmAction] = useState<{
    title: string;
    message: string;
    onConfirm: () => Promise<void>;
  } | null>(null);

  const {
    sortedRows: sortedBackups,
    sortState,
    toggleSort,
  } = useTableSort(backups, {
    file_name: (b) => b.file_name,
    backup_type: (b) => b.backup_type,
    file_size_bytes: (b) => b.file_size_bytes,
    created_at: (b) => b.created_at,
  });

  const loadAll = useCallback(async () => {
    try {
      const [bList, dList, sched] = await Promise.all([
        apiFetch<BackupRecord[]>('/backups'),
        apiFetch<DeviceItem[]>('/devices'),
        apiFetch<AutomationSchedule>('/schedules'),
      ]);
      setBackups(bList);
      setDevices(dList);
      setSchedule(sched);
      if (dList.length > 0 && !targetDeviceId) {
        setTargetDeviceId(dList[0].id);
      }
    } catch (err) {
      pushToast('Không tải được dữ liệu Sao lưu', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [pushToast, targetDeviceId]);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  // Tự động làm mới trạng thái lịch để "Lần chạy gần nhất" cập nhật khi AutoSync/AutoBackup chạy ngầm
  useEffect(() => {
    const timer = window.setInterval(() => {
      apiFetch<AutomationSchedule>('/schedules')
        .then((sched) => setSchedule(sched))
        .catch(() => {});
    }, 10000);
    return () => window.clearInterval(timer);
  }, []);

  const persistSchedule = async (next: AutomationSchedule, toastMsg = 'Đã lưu cấu hình Lịch tự động') => {
    setSavingSchedule(true);
    try {
      const saved = await apiFetch<AutomationSchedule>('/schedules', {
        method: 'PUT',
        body: JSON.stringify(next),
      });
      setSchedule(saved);
      pushToast(toastMsg, 'success');
    } catch (err) {
      pushToast('Lưu cấu hình thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setSavingSchedule(false);
    }
  };

  const handleSaveSchedule = async () => {
    await persistSchedule(schedule);
  };

  const handleRunNow = async (task: 'pull_logs' | 'backup_zip') => {
    try {
      if (task === 'backup_zip') {
        if (!schedule.backup_include_attlog && !schedule.backup_include_user_finger && !schedule.backup_include_db) {
          pushToast('Vui lòng chọn ít nhất 1 thành phần sao lưu trong Lịch Tự động Backup', 'warning');
          return;
        }
        const saved = await apiFetch<AutomationSchedule>('/schedules', {
          method: 'PUT',
          body: JSON.stringify(schedule),
        });
        setSchedule(saved);
      }
      const res = await apiFetch<{ message: string }>('/schedules/run-now', {
        method: 'POST',
        body: JSON.stringify({ task }),
      });
      pushToast('Đã kích hoạt chạy ngay', 'info', res.message);
      setTimeout(loadAll, 2500);
      setTimeout(loadAll, 6000);
    } catch (err) {
      pushToast('Không thể kích hoạt', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleCreateBackup = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!incAttlog && !incUserFinger && !incDb) {
      pushToast('Vui lòng chọn ít nhất 1 thành phần sao lưu', 'warning');
      return;
    }
    setCreatingBackup(true);
    setCreateOpen(false);
    pushToast('Đang tạo file backup.zip...', 'info', 'Hệ thống đang đóng gói dữ liệu ở nền, vui lòng chờ...');
    try {
      const rec = await apiFetch<BackupRecord>('/backups', {
        method: 'POST',
        body: JSON.stringify({
          device_id: createDeviceId || null,
          include_attlog: incAttlog,
          include_user_finger: incUserFinger,
          include_db: incDb,
        }),
      });
      pushToast('Đã tạo file backup.zip thành công', 'success', rec.file_name);
      await loadAll();
    } catch (err) {
      pushToast('Tạo backup thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setCreatingBackup(false);
    }
  };

  const handleDownloadBackup = async (b: BackupRecord) => {
    try {
      const token = getAccessToken();
      const resp = await fetch(`/api/v1/backups/${b.id}/download`, {
        headers: token ? { Authorization: `Bearer ${token}` } : {},
      });
      if (!resp.ok) {
        const j = await resp.json().catch(() => null);
        throw new Error(j?.error?.message || `Lỗi HTTP ${resp.status}`);
      }
      const blob = await resp.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = b.file_name;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      pushToast('Đang tải file backup.zip', 'success', b.file_name);
    } catch (err) {
      pushToast('Tải file thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleUploadZip = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;

    setUploadingZip(true);
    try {
      const token = getAccessToken();
      const form = new FormData();
      form.append('file', file);
      const resp = await fetch('/api/v1/backups/inspect-zip', {
        method: 'POST',
        headers: token ? { Authorization: `Bearer ${token}` } : {},
        body: form,
      });
      const json = await resp.json().catch(() => null);
      if (!resp.ok || !json?.success) {
        throw new Error(json?.error?.message || `Lỗi HTTP ${resp.status}`);
      }
      const inspect = json.data as InspectZipResult;
      if (devices.length > 0 && !targetDeviceId) {
        setTargetDeviceId(devices[0].id);
      }
      setReverseTarget({
        inspect,
        label: inspect.file_name,
      });
    } catch (err) {
      pushToast('Không đọc được file backup.zip', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setUploadingZip(false);
    }
  };

  const handleStartReverseSync = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!reverseTarget || !targetDeviceId) {
      pushToast('Vui lòng chọn máy chấm công đích', 'warning');
      return;
    }
    setStartingReverse(true);
    try {
      const res = await apiFetch<{ job_id: string; message: string }>('/backups/restore-to-device', {
        method: 'POST',
        body: JSON.stringify({
          target_device_id: targetDeviceId,
          backup_id: reverseTarget.backup_id || null,
          temp_upload_id: reverseTarget.inspect?.temp_upload_id || null,
          conflict_mode: conflictMode,
        }),
      });
      pushToast('Bắt đầu đồng bộ ngược 2 giai đoạn', 'info', res.message);
      setReverseTarget(null);
      setTimeout(loadAll, 2000);
    } catch (err) {
      pushToast('Không thể đồng bộ ngược', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setStartingReverse(false);
    }
  };

  return (
    <div className="space-y-5">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold">Sao lưu &amp; Tự động</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Lập lịch tự động tải công, sao lưu Data/User/Vân tay ra file <code>.zip</code> và đồng bộ ngược an toàn lên MCC khác
          </p>
        </div>
        <button
          onClick={handleSaveSchedule}
          disabled={savingSchedule}
          className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white text-xs font-semibold disabled:opacity-50"
        >
          <Save className="h-3.5 w-3.5" />
          {savingSchedule ? 'Đang lưu...' : 'Lưu cấu hình lịch'}
        </button>
      </div>

      {/* 2 Scheduler Cards */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 text-xs">
        {/* Card 1: Schedule tải dữ liệu chấm công */}
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2 font-bold text-sm">
              <CalendarClock className="h-4 w-4 text-accent" />
              <span>Lịch Tự động Tải dữ liệu chấm công</span>
            </div>
            <label className="inline-flex items-center gap-1.5 cursor-pointer font-semibold">
              <input
                type="checkbox"
                checked={schedule.pull_enabled}
                onChange={(e) => {
                  const next = { ...schedule, pull_enabled: e.target.checked };
                  setSchedule(next);
                  persistSchedule(
                    next,
                    next.pull_enabled ? 'Đã bật & lưu Lịch tự động tải công' : 'Đã tắt Lịch tự động tải công'
                  );
                }}
              />
              <span>{schedule.pull_enabled ? 'Đang bật' : 'Đang tắt'}</span>
            </label>
          </div>

          <div className="grid grid-cols-2 gap-3 items-end">
            <div>
              <label className="block font-medium text-slate-600 dark:text-slate-300 mb-1">
                Chu kỳ tải công (phút)
              </label>
              <input
                type="number"
                min={1}
                max={1440}
                value={schedule.pull_interval_minutes}
                onChange={(e) =>
                  setSchedule((s) => ({ ...s, pull_interval_minutes: Number(e.target.value) || 30 }))
                }
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
              />
            </div>
            <button
              type="button"
              onClick={() => handleRunNow('pull_logs')}
              className="inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-lg border border-accent text-accent hover:bg-accent-soft font-semibold"
            >
              <Play className="h-3.5 w-3.5" /> Tải công ngay
            </button>
          </div>

          <div className="text-[11px] text-slate-500">
            Lần chạy gần nhất:{' '}
            <span className="font-mono">
              {schedule.last_pull_at ? formatDateTimeVN(schedule.last_pull_at) : 'Chưa chạy lần nào'}
            </span>
          </div>
        </div>

        {/* Card 2: Schedule Backup Data, User, Finger & DB */}
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2 font-bold text-sm">
              <DatabaseBackup className="h-4 w-4 text-accent" />
              <span>Lịch Tự động Backup (.zip)</span>
            </div>
            <label className="inline-flex items-center gap-1.5 cursor-pointer font-semibold">
              <input
                type="checkbox"
                checked={schedule.backup_enabled}
                onChange={(e) => {
                  const next = { ...schedule, backup_enabled: e.target.checked };
                  setSchedule(next);
                  persistSchedule(
                    next,
                    next.backup_enabled ? 'Đã bật & lưu Lịch tự động Backup' : 'Đã tắt Lịch tự động Backup'
                  );
                }}
              />
              <span>{schedule.backup_enabled ? 'Đang bật' : 'Đang tắt'}</span>
            </label>
          </div>

          <div className="grid grid-cols-3 gap-2">
            <div>
              <label className="block font-medium mb-1">Tần suất</label>
              <select
                value={schedule.backup_frequency}
                onChange={(e) =>
                  setSchedule((s) => ({ ...s, backup_frequency: e.target.value as 'daily' | 'weekly' }))
                }
                className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="daily">Hàng ngày</option>
                <option value="weekly">Hàng tuần</option>
              </select>
            </div>
            {schedule.backup_frequency === 'weekly' && (
              <div>
                <label className="block font-medium mb-1">Ngày</label>
                <select
                  value={schedule.backup_weekday}
                  onChange={(e) =>
                    setSchedule((s) => ({ ...s, backup_weekday: Number(e.target.value) }))
                  }
                  className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  {WEEKDAYS.map((w) => (
                    <option key={w.val} value={w.val}>
                      {w.label}
                    </option>
                  ))}
                </select>
              </div>
            )}
            <div>
              <label className="block font-medium mb-1">Giờ chạy</label>
              <input
                type="time"
                value={schedule.backup_time_hhmm}
                onChange={(e) => setSchedule((s) => ({ ...s, backup_time_hhmm: e.target.value }))}
                className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Giữ tối đa (bản)</label>
              <input
                type="number"
                min={1}
                max={365}
                value={schedule.retention_count}
                onChange={(e) =>
                  setSchedule((s) => ({ ...s, retention_count: Number(e.target.value) || 10 }))
                }
                className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
              />
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap gap-3 text-[11px]">
              <label className="inline-flex items-center gap-1 cursor-pointer">
                <input
                  type="checkbox"
                  checked={schedule.backup_include_attlog}
                  onChange={(e) =>
                    setSchedule((s) => ({ ...s, backup_include_attlog: e.target.checked }))
                  }
                />
                Data chấm công
              </label>
              <label className="inline-flex items-center gap-1 cursor-pointer">
                <input
                  type="checkbox"
                  checked={schedule.backup_include_user_finger}
                  onChange={(e) =>
                    setSchedule((s) => ({ ...s, backup_include_user_finger: e.target.checked }))
                  }
                />
                User &amp; Vân tay
              </label>
              <label className="inline-flex items-center gap-1 cursor-pointer">
                <input
                  type="checkbox"
                  checked={schedule.backup_include_db}
                  onChange={(e) =>
                    setSchedule((s) => ({ ...s, backup_include_db: e.target.checked }))
                  }
                />
                Database SQLite
              </label>
            </div>
            <button
              type="button"
              onClick={() => handleRunNow('backup_zip')}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-accent text-accent hover:bg-accent-soft font-semibold"
            >
              <Play className="h-3.5 w-3.5" /> Backup ngay
            </button>
          </div>

          <div className="text-[11px] text-slate-500">
            Lần sao lưu gần nhất:{' '}
            <span className="font-mono">
              {schedule.last_backup_at ? formatDateTimeVN(schedule.last_backup_at) : 'Chưa chạy lần nào'}
            </span>
          </div>
        </div>
      </div>

      {/* Section 2: Quản lý file backup.zip */}
      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-hidden">
        <div className="p-4 border-b border-slate-200 dark:border-slate-800 flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2 font-bold text-sm">
            <Archive className="h-4 w-4 text-accent" />
            <span>Quản lý file backup.zip ({backups.length})</span>
          </div>
          <div className="flex items-center gap-2 flex-wrap">
            <button
              onClick={loadAll}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <RefreshCw className="h-3.5 w-3.5" /> Làm mới
            </button>
            <input
              ref={fileInputRef}
              type="file"
              accept=".zip"
              className="hidden"
              onChange={handleUploadZip}
            />
            <button
              onClick={() => fileInputRef.current?.click()}
              disabled={uploadingZip}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-accent text-accent hover:bg-accent-soft text-xs font-semibold disabled:opacity-50"
            >
              <Upload className="h-3.5 w-3.5" />
              {uploadingZip ? 'Đang đọc file...' : 'Tải lên backup.zip'}
            </button>
            <button
              onClick={() => setCreateOpen(true)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white text-xs font-semibold"
            >
              <Plus className="h-3.5 w-3.5" /> Tạo Backup .zip thủ công
            </button>
          </div>
        </div>

        <div className="overflow-x-auto">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                <th className="p-3 w-12 text-center">STT</th>
                <SortableTh label="Tên file (.zip)" sortKey="file_name" sortState={sortState} onSort={toggleSort} />
                <SortableTh label="Loại" sortKey="backup_type" sortState={sortState} onSort={toggleSort} />
                <SortableTh label="Dung lượng" sortKey="file_size_bytes" sortState={sortState} onSort={toggleSort} />
                <SortableTh label="Thời gian tạo" sortKey="created_at" sortState={sortState} onSort={toggleSort} />
                <th className="p-3 text-right">Thao tác</th>
              </tr>
            </thead>
            <tbody>
              {loading ? (
                <tr>
                  <td colSpan={6} className="p-6 text-center text-slate-400">
                    Đang tải danh sách backup...
                  </td>
                </tr>
              ) : backups.length === 0 ? (
                <tr>
                  <td colSpan={6} className="p-6 text-center text-slate-400">
                    Chưa có file backup.zip nào. Bấm "Tạo Backup .zip thủ công" để bắt đầu.
                  </td>
                </tr>
              ) : (
                sortedBackups.map((b, idx) => (
                  <tr
                    key={b.id}
                    className="border-b border-slate-100 dark:border-slate-800/70 hover:bg-slate-50/70 dark:hover:bg-slate-800/30"
                  >
                    <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                    <td className="p-3 font-mono font-semibold text-slate-900 dark:text-slate-100">
                      {b.file_name}
                    </td>
                    <td className="p-3">
                      <span className="px-2 py-0.5 rounded-full bg-slate-100 dark:bg-slate-800 text-[11px] font-medium">
                        {b.backup_type === 'db_sqlite' ? 'Database' : 'MCC + Data'}
                      </span>
                    </td>
                    <td className="p-3 font-mono">{formatBytes(b.file_size_bytes)}</td>
                    <td className="p-3 font-mono text-[11px] text-slate-500">{formatDateTimeVN(b.created_at)}</td>
                    <td className="p-3">
                      <div className="flex items-center justify-end gap-1.5">
                        <button
                          onClick={() => {
                            if (devices.length > 0 && !targetDeviceId) {
                              setTargetDeviceId(devices[0].id);
                            }
                            setReverseTarget({ backup_id: b.id, label: b.file_name });
                          }}
                          title="Đồng bộ ngược lên MCC khác (2 giai đoạn: Backup -> Đồng bộ)"
                          className="h-7 px-2.5 rounded-lg bg-accent hover:bg-accent-hover text-white inline-flex items-center gap-1 text-[11px] font-semibold"
                        >
                          <UploadCloud className="h-3.5 w-3.5" /> Đẩy lên MCC
                        </button>
                        <button
                          onClick={() => handleDownloadBackup(b)}
                          title="Tải file backup.zip về máy"
                          className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
                        >
                          <Download className="h-3.5 w-3.5" />
                        </button>
                        {user.role === 'admin' && (
                          <button
                            onClick={() =>
                              setConfirmAction({
                                title: 'Khôi phục Database SQLite',
                                message: `Hệ thống sẽ tự động tạo bản pre_restore trước khi khôi phục Database từ "${b.file_name}". Tiếp tục?`,
                                onConfirm: async () => {
                                  const res = await apiFetch<{ message: string }>(`/backups/${b.id}/restore`, {
                                    method: 'POST',
                                  });
                                  pushToast('Khôi phục DB thành công', 'success', res.message);
                                  await loadAll();
                                },
                              })
                            }
                            title="Khôi phục Database SQLite (Admin)"
                            className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-amber-50 dark:hover:bg-amber-950/30 text-amber-600"
                          >
                            <RotateCcw className="h-3.5 w-3.5" />
                          </button>
                        )}
                        <button
                          onClick={() =>
                            setConfirmAction({
                              title: 'Xóa file backup.zip',
                              message: `Xác nhận xóa vĩnh viễn file "${b.file_name}"?`,
                              onConfirm: async () => {
                                await apiFetch(`/backups/${b.id}`, { method: 'DELETE' });
                                pushToast('Đã xóa file backup', 'success');
                                await loadAll();
                              },
                            })
                          }
                          title="Xóa file backup"
                          className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-rose-50 dark:hover:bg-rose-950/30 text-rose-600"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Modal Tạo Backup .zip thủ công */}
      {createOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleCreateBackup}
            className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-4 shadow-xl text-xs"
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-bold text-base">
                <Archive className="h-4 w-4 text-accent" />
                <span>Tạo Backup .zip thủ công</span>
              </div>
              <button
                type="button"
                onClick={() => setCreateOpen(false)}
                className="text-slate-400 hover:text-slate-600"
              >
                ✕
              </button>
            </div>

            <div>
              <label className="block font-medium mb-1">Phạm vi Máy chấm công</label>
              <select
                value={createDeviceId}
                onChange={(e) => setCreateDeviceId(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="">Tất cả máy chấm công đang hoạt động ({devices.filter((d) => d.is_active).length})</option>
                {devices.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name} ({d.ip_address}:{d.port})
                  </option>
                ))}
              </select>
            </div>

            <div className="space-y-2">
              <label className="block font-medium">Thành phần đóng gói vào .zip</label>
              <label className="flex items-center gap-2 cursor-pointer">
                <input type="checkbox" checked={incAttlog} onChange={(e) => setIncAttlog(e.target.checked)} />
                <span>Dữ liệu chấm công (<code>*_attlog.dat</code>)</span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={incUserFinger}
                  onChange={(e) => setIncUserFinger(e.target.checked)}
                />
                <span>Nhân viên &amp; Vân tay (<code>*_user_finger.dat</code>)</span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer">
                <input type="checkbox" checked={incDb} onChange={(e) => setIncDb(e.target.checked)} />
                <span>Cơ sở dữ liệu SQLite (<code>database_sqlite.db</code>)</span>
              </label>
            </div>

            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setCreateOpen(false)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Đóng
              </button>
              <button
                type="submit"
                disabled={creatingBackup}
                className="px-4 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white font-semibold disabled:opacity-50"
              >
                {creatingBackup ? 'Đang nén .zip...' : 'Tạo Backup .zip'}
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Modal Đồng bộ ngược 2 giai đoạn lên MCC đích */}
      {reverseTarget && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleStartReverseSync}
            className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3.5 shadow-xl text-xs"
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-bold text-base">
                <UploadCloud className="h-4 w-4 text-accent" />
                <span>Đồng bộ ngược lên MCC</span>
              </div>
              <button
                type="button"
                onClick={() => setReverseTarget(null)}
                className="text-slate-400 hover:text-slate-600"
              >
                ✕
              </button>
            </div>

            <div className="p-2.5 rounded-lg bg-slate-50 dark:bg-slate-800/60 space-y-1">
              <div className="text-[11px] text-slate-500">File nguồn:</div>
              <div className="font-mono font-bold">{reverseTarget.label}</div>
              {reverseTarget.inspect && (
                <div className="text-[11px] text-emerald-600 dark:text-emerald-400 font-medium">
                  Phát hiện: {reverseTarget.inspect.users_count} User • {reverseTarget.inspect.fingers_count} Vân tay
                </div>
              )}
            </div>

            <div>
              <label className="block font-medium mb-1">Chọn Máy chấm công đích *</label>
              <select
                value={targetDeviceId}
                onChange={(e) => setTargetDeviceId(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                {devices.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name} ({d.ip_address}:{d.port})
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="block font-medium mb-1">Xử lý trùng mã chấm công trên máy đích</label>
              <div className="flex gap-4">
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="radio"
                    name="conflictMode"
                    checked={conflictMode === 'skip'}
                    onChange={() => setConflictMode('skip')}
                  />
                  <span>Bỏ qua nếu đã có</span>
                </label>
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="radio"
                    name="conflictMode"
                    checked={conflictMode === 'overwrite'}
                    onChange={() => setConflictMode('overwrite')}
                  />
                  <span>Ghi đè dữ liệu</span>
                </label>
              </div>
            </div>

            <div className="p-2.5 rounded-lg bg-accent-soft border border-accent/20 space-y-1">
              <div className="flex items-center gap-1.5 font-semibold text-accent">
                <ShieldCheck className="h-4 w-4" />
                <span>Quy trình bảo vệ 2 giai đoạn</span>
              </div>
              <p className="text-[11px] text-slate-600 dark:text-slate-300">
                1. Tự động Backup toàn bộ Data + User + Vân tay hiện có của máy đích thành file{' '}
                <code>pre_sync_*.zip</code>. Nếu bước này lỗi, tiến trình sẽ dừng ngay.
                <br />
                2. Đẩy User &amp; Vân tay từ <code>backup.zip</code> lên máy đích.
              </p>
            </div>

            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setReverseTarget(null)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={startingReverse || devices.length === 0}
                className="px-4 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white font-semibold disabled:opacity-50"
              >
                {startingReverse ? 'Đang khởi chạy...' : 'Bắt đầu (Backup → Đồng bộ)'}
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Modal Xác nhận 2 bước */}
      {confirmAction && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <div className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-4 shadow-xl">
            <div className="flex items-center gap-2.5 text-amber-600 font-bold">
              <AlertTriangle className="h-5 w-5" />
              <span>{confirmAction.title}</span>
            </div>
            <p className="text-xs text-slate-600 dark:text-slate-300">{confirmAction.message}</p>
            <div className="flex justify-end gap-2">
              <button
                onClick={() => setConfirmAction(null)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs"
              >
                Hủy bỏ
              </button>
              <button
                onClick={async () => {
                  try {
                    await confirmAction.onConfirm();
                  } catch (err) {
                    pushToast('Thao tác thất bại', 'error', err instanceof Error ? err.message : String(err));
                  } finally {
                    setConfirmAction(null);
                  }
                }}
                className="px-3 py-1.5 rounded-lg bg-rose-600 text-white text-xs font-semibold"
              >
                Xác nhận thực hiện
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
