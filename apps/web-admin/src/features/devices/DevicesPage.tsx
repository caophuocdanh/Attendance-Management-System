import React, { useCallback, useEffect, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  Clock,
  Download,
  Edit2,
  Eraser,
  FileDown,
  Info,
  LayoutGrid,
  List as ListIcon,
  Plus,
  Radar,
  RefreshCw,
  RotateCw,
  ShieldOff,
  SlidersHorizontal,
  Trash2,
  Users,
  Wifi,
  WifiOff,
} from 'lucide-react';
import { apiFetch, getAccessToken } from '../../lib/api';
import { formatDateTimeVN } from '../../lib/dateTime';
import { useToast } from '../../app/ToastProvider';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';

export interface DeviceItem {
  id: string;
  device_code: string;
  name: string;
  serial_number?: string | null;
  ip_address: string;
  port: number;
  mac_address?: string | null;
  driver_type: 'zkteco_tcp' | 'zkteco_adms' | 'hikvision_isapi';
  comm_password?: string | null;
  location_area?: string | null;
  time_offset_minutes: number;
  status: 'online' | 'offline';
  last_sync_at?: string | null;
  last_error?: string | null;
  is_active: boolean;
}

export interface DeviceInfo {
  device_id: string;
  device_code: string;
  name: string;
  driver_type: string;
  device_model: string;
  screen_info: string;
  ip_address: string;
  port: number;
  mac_address?: string | null;
  serial_number?: string | null;
  firmware?: string | null;
  user_count: number;
  user_capacity: number;
  fingerprint_count: number;
  fingerprint_capacity: number;
  attendance_log_count: number;
  attendance_log_capacity: number;
  device_time?: string | null;
  status: string;
}

function toLocalInputValue(d: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

const DeviceTerminalIcon: React.FC<{ online: boolean; className?: string }> = ({ online, className = 'h-10 w-10' }) => (
  <svg
    viewBox="0 0 48 48"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    className={className}
    aria-hidden="true"
  >
    <rect x="6" y="4" width="36" height="40" rx="5" stroke="currentColor" strokeWidth="2.5" fill="currentColor" fillOpacity="0.08" />
    <rect x="11" y="9" width="26" height="13" rx="2" stroke="currentColor" strokeWidth="2" fill="currentColor" fillOpacity="0.14" />
    <circle cx="15" cy="27" r="1.5" fill="currentColor" />
    <circle cx="20" cy="27" r="1.5" fill="currentColor" />
    <circle cx="25" cy="27" r="1.5" fill="currentColor" />
    <circle cx="15" cy="32" r="1.5" fill="currentColor" />
    <circle cx="20" cy="32" r="1.5" fill="currentColor" />
    <circle cx="25" cy="32" r="1.5" fill="currentColor" />
    <rect x="30" y="26" width="7" height="12" rx="3" stroke="currentColor" strokeWidth="2" fill={online ? 'currentColor' : 'none'} fillOpacity={online ? 0.25 : 0} />
    <path d="M12 37H25" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
  </svg>
);

export const DevicesPage: React.FC = () => {
  const { pushToast } = useToast();
  const [devices, setDevices] = useState<DeviceItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [testingAll, setTestingAll] = useState(false);
  const [viewMode, setViewMode] = useState<'grid' | 'list'>(() => {
    return localStorage.getItem('cc_devices_view_mode') === 'list' ? 'list' : 'grid';
  });

  // Modal Thêm / Sửa MCC (5 trường gọn)
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<DeviceItem | null>(null);
  const [name, setName] = useState('');
  const [ipAddress, setIpAddress] = useState('');
  const [port, setPort] = useState('4370');
  const [commPassword, setCommPassword] = useState('0');
  const [driverType, setDriverType] = useState<'zkteco_tcp' | 'zkteco_adms' | 'hikvision_isapi'>('zkteco_tcp');
  const [errors, setErrors] = useState<Record<string, string>>({});

  // Modal Tiện ích & Dữ liệu MCC (Đồng bộ thời gian, Xóa dữ liệu chấm công, Xóa quản lý)
  const [utilityDevice, setUtilityDevice] = useState<DeviceItem | null>(null);
  const [utilityTab, setUtilityTab] = useState<'time' | 'data'>('time');
  const [timeMode, setTimeMode] = useState<'realtime' | 'custom'>('realtime');
  const [customDatetime, setCustomDatetime] = useState(() => toLocalInputValue(new Date()));
  const [offsetMinutes, setOffsetMinutes] = useState(0);
  const [syncingTime, setSyncingTime] = useState(false);

  // Modal Xác nhận 2 bước
  const [confirmAction, setConfirmAction] = useState<{
    title: string;
    message: string;
    onConfirm: () => Promise<void>;
  } | null>(null);

  // Modal Thông tin chi tiết MCC
  const [infoTarget, setInfoTarget] = useState<DeviceItem | null>(null);
  const [deviceInfo, setDeviceInfo] = useState<DeviceInfo | null>(null);
  const [loadingInfo, setLoadingInfo] = useState(false);
  const [infoError, setInfoError] = useState<string | null>(null);
  const [backupTarget, setBackupTarget] = useState<DeviceItem | null>(null);
  const [backingUpKind, setBackingUpKind] = useState<'attlog' | 'user_finger' | null>(null);

  // Modal Scan MCC
  const [scanOpen, setScanOpen] = useState(false);
  const [subnets, setSubnets] = useState<{ interface_name: string; local_ip: string; subnet_prefix: string }[]>([]);
  const [scanMode, setScanMode] = useState<'auto' | 'manual'>('auto');
  const [scanPrefix, setScanPrefix] = useState('192.168.1');
  const [scanStart, setScanStart] = useState('1');
  const [scanEnd, setScanEnd] = useState('254');
  const [scanPort, setScanPort] = useState('4370');
  const [scanDriver, setScanDriver] = useState<'zkteco_tcp' | 'hikvision_isapi'>('zkteco_tcp');
  const [scanning, setScanning] = useState(false);
  const [scannedList, setScannedList] = useState<
    { ip_address: string; port: number; driver_type: string; already_added: boolean }[]
  >([]);

  const loadDevices = useCallback(async () => {
    try {
      const data = await apiFetch<DeviceItem[]>('/devices');
      setDevices(data);
    } catch (e) {
      pushToast('Không tải được danh sách MCC', 'error', e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [pushToast]);

  useEffect(() => {
    loadDevices();
  }, [loadDevices]);

  const {
    sortedRows: sortedDevices,
    sortState,
    toggleSort,
  } = useTableSort(devices, {
    name: (d) => d.name,
    ip: (d) => `${d.ip_address}:${d.port}`,
    sn: (d) => d.serial_number || d.mac_address || '',
    status: (d) => d.status,
  });

  const openCreate = () => {
    setEditing(null);
    setName('');
    setIpAddress('');
    setPort('4370');
    setCommPassword('0');
    setDriverType('zkteco_tcp');
    setErrors({});
    setModalOpen(true);
  };

  const openEdit = (d: DeviceItem) => {
    setEditing(d);
    setName(d.name);
    setIpAddress(d.ip_address);
    setPort(String(d.port));
    setCommPassword(d.comm_password || '0');
    setDriverType(d.driver_type);
    setErrors({});
    setModalOpen(true);
  };

  const openUtilityModal = (d: DeviceItem, tab: 'time' | 'data' = 'time') => {
    setUtilityDevice(d);
    setUtilityTab(tab);
    setTimeMode('realtime');
    setCustomDatetime(toLocalInputValue(new Date()));
    setOffsetMinutes(d.time_offset_minutes || 0);
  };

  const openDeviceInfoModal = async (d: DeviceItem) => {
    setInfoTarget(d);
    setDeviceInfo(null);
    setInfoError(null);
    setLoadingInfo(true);
    try {
      const info = await apiFetch<DeviceInfo>(`/devices/${d.id}/info`);
      setDeviceInfo(info);
      await loadDevices();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setInfoError(msg);
      pushToast('Không tải được thông tin MCC', 'error', msg);
    } finally {
      setLoadingInfo(false);
    }
  };

  const handleBackupDat = async (d: DeviceItem, kind: 'attlog' | 'user_finger') => {
    if (backingUpKind) return;
    setBackingUpKind(kind);
    const label = kind === 'user_finger' ? 'User & Vân tay' : 'Data chấm công';
    pushToast(`Đang sao lưu ${label} (.dat)...`, 'info', `Đang trích xuất từ máy "${d.name}", vui lòng chờ...`);
    try {
      const token = getAccessToken();
      const resp = await fetch(`/api/v1/devices/${d.id}/backup-dat?kind=${kind}`, {
        method: 'POST',
        headers: token ? { Authorization: `Bearer ${token}` } : {},
      });
      if (!resp.ok) {
        const json = await resp.json().catch(() => null);
        throw new Error(json?.error?.message || `Lỗi HTTP ${resp.status}`);
      }
      const blob = await resp.blob();
      const disp = resp.headers.get('content-disposition') || '';
      const utf8Match = disp.match(/filename\*=UTF-8''([^;]+)/i);
      const asciiMatch = disp.match(/filename="([^"]+)"/);
      const safeName = d.name.trim().replace(/[\\/:*?"<>|\s]+/g, '_') || 'MCC';
      const now = new Date();
      const pad = (n: number) => String(n).padStart(2, '0');
      const ts = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}_${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
      const fileName =
        (utf8Match?.[1] ? decodeURIComponent(utf8Match[1]) : asciiMatch?.[1]) ||
        `${safeName}_${d.ip_address}_${ts}_${kind === 'user_finger' ? 'user_finger' : 'attlog'}.dat`;
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = fileName;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      pushToast(`Đã xuất file ${label} (.dat)`, 'success', fileName);
    } catch (err) {
      pushToast(`Backup ${label} thất bại`, 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setBackingUpKind(null);
    }
  };

  const openScanModal = async () => {
    setScanOpen(true);
    setScannedList([]);
    try {
      const list = await apiFetch<{ interface_name: string; local_ip: string; subnet_prefix: string }[]>(
        '/devices/network-subnets'
      );
      setSubnets(list);
      if (list.length > 0) {
        setScanMode('auto');
        setScanPrefix(list[0].subnet_prefix);
      } else {
        setScanMode('manual');
      }
    } catch {
      setScanMode('manual');
    }
  };

  const handleScan = async (e: React.FormEvent) => {
    e.preventDefault();
    setScanning(true);
    setScannedList([]);
    try {
      const found = await apiFetch<
        { ip_address: string; port: number; driver_type: string; already_added: boolean }[]
      >('/devices/scan', {
        method: 'POST',
        body: JSON.stringify({
          subnet_prefix: scanPrefix.trim(),
          start_host: Number(scanStart) || 1,
          end_host: Number(scanEnd) || 254,
          port: Number(scanPort) || 4370,
          driver_type: scanDriver,
        }),
      });
      setScannedList(found);
      pushToast(
        'Quét mạng hoàn tất',
        found.length > 0 ? 'success' : 'info',
        `Tìm thấy ${found.length} thiết bị mở cổng ${scanPort}`
      );
    } catch (err) {
      pushToast('Lỗi quét mạng MCC', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setScanning(false);
    }
  };

  const handleAddFromScan = async (item: { ip_address: string; port: number; driver_type: string }) => {
    try {
      await apiFetch('/devices', {
        method: 'POST',
        body: JSON.stringify({
          name: `MCC ${item.ip_address}`,
          ip_address: item.ip_address,
          port: item.port,
          comm_password: '0',
          driver_type: item.driver_type,
        }),
      });
      pushToast(`Đã thêm MCC ${item.ip_address}`, 'success');
      setScannedList((prev) =>
        prev.map((x) => (x.ip_address === item.ip_address ? { ...x, already_added: true } : x))
      );
      await loadDevices();
    } catch (err) {
      pushToast('Thêm MCC thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    const errs: Record<string, string> = {};
    if (!name.trim()) errs.name = 'Vui lòng nhập Tên máy';
    if (!ipAddress.trim()) errs.ip_address = 'Vui lòng nhập Địa chỉ IP';
    if (Object.keys(errs).length > 0) {
      setErrors(errs);
      return;
    }

    try {
      if (editing) {
        await apiFetch(`/devices/${editing.id}`, {
          method: 'PUT',
          body: JSON.stringify({
            name: name.trim(),
            ip_address: ipAddress.trim(),
            port: Number(port) || 4370,
            comm_password: commPassword.trim() || null,
            driver_type: driverType,
          }),
        });
        pushToast('Đã cập nhật máy chấm công', 'success');
      } else {
        await apiFetch('/devices', {
          method: 'POST',
          body: JSON.stringify({
            name: name.trim(),
            ip_address: ipAddress.trim(),
            port: Number(port) || 4370,
            comm_password: commPassword.trim() || null,
            driver_type: driverType,
          }),
        });
        pushToast('Đã thêm máy chấm công mới', 'success');
      }
      setModalOpen(false);
      await loadDevices();
    } catch (err) {
      pushToast('Lưu MCC thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleTestAll = async () => {
    if (devices.length === 0) {
      pushToast('Chưa có máy chấm công nào để kiểm tra', 'warning');
      return;
    }
    setTestingAll(true);
    try {
      const res = await apiFetch<{ total: number; online: number; offline: number }>('/devices/test-all', {
        method: 'POST',
      });
      pushToast(
        'Đã kiểm tra kết nối tất cả MCC',
        res.offline > 0 ? 'warning' : 'success',
        `Tổng: ${res.total} | Online: ${res.online} | Offline: ${res.offline}`
      );
      await loadDevices();
    } catch (err) {
      pushToast('Lỗi kiểm tra kết nối', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setTestingAll(false);
    }
  };

  const handleConfirmSyncTime = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!utilityDevice) return;
    setSyncingTime(true);
    try {
      const payload: { offset_minutes: number; custom_datetime?: string } = {
        offset_minutes: offsetMinutes,
      };
      if (timeMode === 'custom' && customDatetime) {
        payload.custom_datetime = new Date(customDatetime).toISOString();
      }
      const res = await apiFetch<{ message: string }>(`/devices/${utilityDevice.id}/sync-time`, {
        method: 'POST',
        body: JSON.stringify(payload),
      });
      pushToast('Đồng bộ thời gian thành công', 'success', res.message);
      setUtilityDevice(null);
    } catch (err) {
      pushToast('Đồng bộ giờ thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setSyncingTime(false);
    }
  };

  const [pullingEmpDeviceId, setPullingEmpDeviceId] = useState<string | null>(null);

  const handlePullLogs = async (d: DeviceItem) => {
    try {
      const res = await apiFetch<{ job_id: string; message: string }>(`/devices/${d.id}/pull-logs`, {
        method: 'POST',
      });
      pushToast('Đang tải công từ MCC', 'info', res.message);
    } catch (err) {
      pushToast('Không thể tải công', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handlePullEmployees = async (d: DeviceItem) => {
    setPullingEmpDeviceId(d.id);
    try {
      const res = await apiFetch<{ added?: number; updated?: number; skipped?: number }>(
        `/devices/${d.id}/sync-employees`,
        {
          method: 'POST',
          body: JSON.stringify({ direction: 'pull', conflict: 'skip' }),
        }
      );
      pushToast(
        `Đã tải nhân viên từ '${d.name}'`,
        'success',
        `Thêm mới: ${res.added ?? 0} | Bổ sung/Cập nhật: ${res.updated ?? 0} | Bỏ qua: ${res.skipped ?? 0}`
      );
      await loadDevices();
    } catch (err) {
      pushToast(`Không thể tải nhân viên từ '${d.name}'`, 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setPullingEmpDeviceId(null);
    }
  };

  const previewSyncDate = (() => {
    const base = timeMode === 'custom' && customDatetime ? new Date(customDatetime) : new Date();
    if (Number.isNaN(base.getTime())) return '—';
    const target = new Date(base.getTime() + offsetMinutes * 60_000);
    return target.toLocaleString('vi-VN');
  })();

  const switchViewMode = (m: 'grid' | 'list') => {
    setViewMode(m);
    localStorage.setItem('cc_devices_view_mode', m);
  };

  const renderDeviceActions = (d: DeviceItem) => (
    <div className="flex items-center justify-end gap-1.5 flex-wrap">
      <button
        onClick={() => handlePullEmployees(d)}
        disabled={pullingEmpDeviceId === d.id}
        title="Tải nhân viên & sinh trắc học từ MCC"
        className="h-7 px-2.5 rounded-lg border border-accent text-accent hover:bg-accent-soft inline-flex items-center gap-1.5 text-[11px] font-semibold transition-colors disabled:opacity-50"
      >
        <Users className="h-3.5 w-3.5" />
        {pullingEmpDeviceId === d.id ? 'Đang tải...' : 'Tải NV'}
      </button>
      <button
        onClick={() => handlePullLogs(d)}
        title="Tải dữ liệu chấm công"
        className="h-7 px-2.5 rounded-lg bg-accent hover:bg-accent-hover text-white inline-flex items-center gap-1.5 text-[11px] font-semibold transition-colors"
      >
        <Download className="h-3.5 w-3.5" /> Tải công
      </button>
      <button
        onClick={() => openDeviceInfoModal(d)}
        title="Thông tin máy chấm công"
        className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-accent transition-colors"
      >
        <Info className="h-3.5 w-3.5" />
      </button>
      <button
        onClick={() => openUtilityModal(d, 'time')}
        title="Tiện ích MCC (Đồng bộ giờ, Khởi động lại, Xóa dữ liệu)"
        className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-700 dark:text-slate-200 transition-colors"
      >
        <SlidersHorizontal className="h-3.5 w-3.5" />
      </button>
      <button
        onClick={() => setBackupTarget(d)}
        title="Sao lưu file .dat (Data & User/Vân tay)"
        className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-600 dark:text-slate-300 transition-colors"
      >
        <FileDown className="h-3.5 w-3.5" />
      </button>
      <button
        onClick={() => openEdit(d)}
        title="Sửa cấu hình MCC"
        className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-600 dark:text-slate-300 transition-colors"
      >
        <Edit2 className="h-3.5 w-3.5" />
      </button>
      <button
        onClick={() =>
          setConfirmAction({
            title: 'Xóa Máy chấm công',
            message: `Xác nhận xóa máy "${d.name}" (${d.device_code}) khỏi danh sách quản lý?`,
            onConfirm: async () => {
              await apiFetch(`/devices/${d.id}`, { method: 'DELETE' });
              pushToast('Đã xóa máy chấm công', 'success');
              await loadDevices();
            },
          })
        }
        title="Xóa máy khỏi danh sách"
        className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-rose-50 dark:hover:bg-rose-950/30 text-rose-600 transition-colors"
      >
        <Trash2 className="h-3.5 w-3.5" />
      </button>
    </div>
  );

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold">Quản lý Máy chấm công (MCC)</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Quản lý kết nối, đồng bộ dữ liệu và cấu hình máy chấm công
          </p>
        </div>
        <div className="flex items-center gap-2 flex-wrap">
          <div className="inline-flex rounded-lg border border-slate-300 dark:border-slate-700 overflow-hidden bg-white dark:bg-slate-900">
            <button
              onClick={() => switchViewMode('grid')}
              title="Hiển thị dạng Lưới (Grid)"
              aria-label="Chế độ Grid"
              className={`px-2.5 py-1.5 inline-flex items-center gap-1 text-xs font-medium transition-colors ${
                viewMode === 'grid'
                  ? 'bg-accent text-white'
                  : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
              }`}
            >
              <LayoutGrid className="h-3.5 w-3.5" /> Grid
            </button>
            <button
              onClick={() => switchViewMode('list')}
              title="Hiển thị dạng Danh sách (List)"
              aria-label="Chế độ List"
              className={`px-2.5 py-1.5 inline-flex items-center gap-1 text-xs font-medium transition-colors ${
                viewMode === 'list'
                  ? 'bg-accent text-white'
                  : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
              }`}
            >
              <ListIcon className="h-3.5 w-3.5" /> List
            </button>
          </div>
          <button
            onClick={loadDevices}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <RefreshCw className="h-3.5 w-3.5" /> Làm mới
          </button>
          <button
            onClick={handleTestAll}
            disabled={testingAll}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-accent text-accent hover:bg-accent-soft text-xs font-semibold disabled:opacity-50"
          >
            <Activity className="h-3.5 w-3.5" />
            {testingAll ? 'Đang kiểm tra...' : 'Kiểm tra kết nối'}
          </button>
          <button
            onClick={openScanModal}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-xs font-semibold"
          >
            <Radar className="h-3.5 w-3.5 text-accent" /> Scan MCC
          </button>
          <button
            onClick={openCreate}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white text-xs font-semibold"
          >
            <Plus className="h-3.5 w-3.5" /> Thêm Máy chấm công
          </button>
        </div>
      </div>

      {/* Danh sách MCC: Grid hoặc List */}
      {loading ? (
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-8 text-center text-xs text-slate-400">
          Đang tải danh sách máy chấm công...
        </div>
      ) : devices.length === 0 ? (
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-8 text-center text-xs text-slate-400">
          Chưa có máy chấm công nào. Bấm "Thêm Máy chấm công" để bắt đầu.
        </div>
      ) : viewMode === 'grid' ? (
        <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4">
          {devices.map((d) => {
            const isOnline = d.status === 'online';
            return (
              <div
                key={d.id}
                className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-4 flex flex-col justify-between gap-3.5 shadow-sm hover:shadow-md transition-shadow"
              >
                <div className="flex items-start gap-3.5">
                  <div
                    className={`h-16 w-16 rounded-2xl border flex items-center justify-center shrink-0 ${
                      isOnline
                        ? 'text-emerald-600 bg-emerald-50 border-emerald-200 dark:text-emerald-400 dark:bg-emerald-950/40 dark:border-emerald-800'
                        : 'text-rose-600 bg-rose-50 border-rose-200 dark:text-rose-400 dark:bg-rose-950/40 dark:border-rose-800'
                    }`}
                  >
                    <DeviceTerminalIcon online={isOnline} className="h-11 w-11" />
                  </div>
                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <h3 className="text-sm font-bold text-slate-900 dark:text-slate-100 truncate">{d.name}</h3>
                        <div className="text-[11px] font-mono text-slate-500">{d.device_code}</div>
                      </div>
                      <span
                        className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-semibold shrink-0 ${
                          isOnline
                            ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-400'
                            : 'bg-rose-100 text-rose-700 dark:bg-rose-950/50 dark:text-rose-400'
                        }`}
                      >
                        {isOnline ? <Wifi className="h-3 w-3" /> : <WifiOff className="h-3 w-3" />}
                        {isOnline ? 'Online' : 'Offline'}
                      </span>
                    </div>
                    <div className="text-xs font-mono text-slate-700 dark:text-slate-300">
                      {d.ip_address}:{d.port}{' '}
                      <span className="text-[11px] text-slate-400">({d.driver_type})</span>
                    </div>
                    <div className="text-[11px] text-slate-500 flex flex-wrap gap-x-3 gap-y-0.5">
                      <span>SN: {d.serial_number || '—'}</span>
                      <span>MAC: {d.mac_address || '—'}</span>
                    </div>
                    {d.last_sync_at && (
                      <div className="text-[10px] text-slate-400">
                        Lần tải cuối: {formatDateTimeVN(d.last_sync_at)}
                      </div>
                    )}
                    {!isOnline && d.last_error && (
                      <div className="text-[10px] text-rose-500 truncate" title={d.last_error}>
                        Lỗi: {d.last_error}
                      </div>
                    )}
                  </div>
                </div>

                <div className="pt-2.5 border-t border-slate-100 dark:border-slate-800 flex items-center justify-between gap-2">
                  {renderDeviceActions(d)}
                </div>
              </div>
            );
          })}
        </div>
      ) : (
        <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
                <th className="p-3 w-12 text-center">STT</th>
                <SortableTh label="Tên máy / Mã" sortKey="name" sortState={sortState} onSort={toggleSort} />
                <SortableTh label="Địa chỉ : Port / Giao thức" sortKey="ip" sortState={sortState} onSort={toggleSort} />
                <SortableTh label="CommKey / SN / MAC" sortKey="sn" sortState={sortState} onSort={toggleSort} />
                <SortableTh label="Trạng thái" sortKey="status" sortState={sortState} onSort={toggleSort} />
                <th className="p-3 text-right">Thao tác</th>
              </tr>
            </thead>
            <tbody>
              {sortedDevices.map((d, idx) => (
                <tr key={d.id} className="border-b border-slate-100 dark:border-slate-800/70 hover:bg-slate-50/70 dark:hover:bg-slate-800/30">
                  <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                  <td className="p-3">
                    <div className="font-semibold text-slate-900 dark:text-slate-100">{d.name}</div>
                    <div className="text-[11px] text-slate-500 font-mono">{d.device_code}</div>
                  </td>
                  <td className="p-3 font-mono">
                    <div>{d.ip_address}:{d.port}</div>
                    <div className="text-[11px] text-slate-500">{d.driver_type}</div>
                  </td>
                  <td className="p-3 text-[11px]">
                    <div>CommKey: {d.comm_password || '0'}</div>
                    <div>SN: {d.serial_number || '—'}</div>
                    <div>MAC: {d.mac_address || '—'}</div>
                  </td>
                  <td className="p-3">
                    <span
                      className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-semibold ${
                        d.status === 'online'
                          ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-400'
                          : 'bg-rose-100 text-rose-700 dark:bg-rose-950/50 dark:text-rose-400'
                      }`}
                    >
                      {d.status === 'online' ? <Wifi className="h-3 w-3" /> : <WifiOff className="h-3 w-3" />}
                      {d.status === 'online' ? 'Online' : 'Offline'}
                    </span>
                    {d.last_sync_at && (
                      <div className="text-[10px] text-slate-400 mt-1">
                        Sync: {formatDateTimeVN(d.last_sync_at)}
                      </div>
                    )}
                  </td>
                  <td className="p-3">{renderDeviceActions(d)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {/* Modal Thêm / Sửa MCC (5 trường gọn) */}
      {modalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleSave}
            className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3 shadow-xl text-xs"
          >
            <h3 className="text-base font-bold">{editing ? 'Cập nhật Máy chấm công' : 'Thêm Máy chấm công'}</h3>

            <div>
              <label className="block font-medium mb-1">Đặt tên máy *</label>
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="VD: Máy chấm công Cổng chính"
                className={`w-full px-2.5 py-1.5 rounded border bg-transparent ${
                  errors.name ? 'border-rose-500' : 'border-slate-300 dark:border-slate-700'
                }`}
              />
              {errors.name && <p className="text-rose-500 mt-0.5">{errors.name}</p>}
            </div>

            <div className="grid grid-cols-3 gap-3">
              <div className="col-span-2">
                <label className="block font-medium mb-1">Địa chỉ IP / Tên miền *</label>
                <input
                  value={ipAddress}
                  onChange={(e) => setIpAddress(e.target.value)}
                  placeholder="192.168.1.201"
                  className={`w-full px-2.5 py-1.5 rounded border bg-transparent ${
                    errors.ip_address ? 'border-rose-500' : 'border-slate-300 dark:border-slate-700'
                  }`}
                />
                {errors.ip_address && <p className="text-rose-500 mt-0.5">{errors.ip_address}</p>}
              </div>
              <div>
                <label className="block font-medium mb-1">Port</label>
                <input
                  type="number"
                  value={port}
                  onChange={(e) => setPort(e.target.value)}
                  placeholder="4370"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-medium mb-1">CommKey</label>
                <input
                  type="text"
                  value={commPassword}
                  onChange={(e) => setCommPassword(e.target.value)}
                  placeholder="0"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Giao thức kết nối</label>
                <select
                  value={driverType}
                  onChange={(e) => setDriverType(e.target.value as any)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  <option value="zkteco_tcp">ZKTeco TCP (4370)</option>
                  <option value="zkteco_adms">ZKTeco ADMS Push</option>
                  <option value="hikvision_isapi">Hikvision ISAPI</option>
                </select>
              </div>
            </div>

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setModalOpen(false)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Đóng
              </button>
              <button type="submit" className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold">
                Lưu thiết bị
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Modal Tiện ích & Dữ liệu MCC (Đồng bộ thời gian, Xóa dữ liệu chấm công, Xóa quản lý) */}
      {utilityDevice && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <div className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-4 shadow-xl text-xs">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-bold text-base">
                <SlidersHorizontal className="h-4 w-4 text-accent" />
                <span>Tiện ích MCC: {utilityDevice.name}</span>
              </div>
              <button
                type="button"
                onClick={() => setUtilityDevice(null)}
                className="text-slate-400 hover:text-slate-600"
              >
                ✕
              </button>
            </div>

            <div className="grid grid-cols-2 border-b border-slate-200 dark:border-slate-800 font-semibold">
              <button
                type="button"
                onClick={() => setUtilityTab('time')}
                className={`py-2 border-b-2 inline-flex items-center justify-center gap-1.5 ${
                  utilityTab === 'time'
                    ? 'border-accent text-accent'
                    : 'border-transparent text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
                }`}
              >
                <Clock className="h-3.5 w-3.5" /> Đồng bộ thời gian
              </button>
              <button
                type="button"
                onClick={() => setUtilityTab('data')}
                className={`py-2 border-b-2 inline-flex items-center justify-center gap-1.5 ${
                  utilityTab === 'data'
                    ? 'border-rose-500 text-rose-600 dark:text-rose-400'
                    : 'border-transparent text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
                }`}
              >
                <Eraser className="h-3.5 w-3.5" /> Xóa dữ liệu MCC
              </button>
            </div>

            {utilityTab === 'time' ? (
              <form onSubmit={handleConfirmSyncTime} className="space-y-3.5">
                <div className="space-y-2">
                  <label className="block font-medium">Nguồn thời gian gốc</label>
                  <div className="flex gap-4">
                    <label className="inline-flex items-center gap-1.5 cursor-pointer">
                      <input
                        type="radio"
                        name="timeMode"
                        checked={timeMode === 'realtime'}
                        onChange={() => setTimeMode('realtime')}
                      />
                      <span>Thời gian thực (Máy chủ)</span>
                    </label>
                    <label className="inline-flex items-center gap-1.5 cursor-pointer">
                      <input
                        type="radio"
                        name="timeMode"
                        checked={timeMode === 'custom'}
                        onChange={() => setTimeMode('custom')}
                      />
                      <span>Tự chỉnh ngày giờ</span>
                    </label>
                  </div>

                  {timeMode === 'custom' && (
                    <input
                      type="datetime-local"
                      value={customDatetime}
                      onChange={(e) => setCustomDatetime(e.target.value)}
                      className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                    />
                  )}
                </div>

                <div className="space-y-2">
                  <label className="block font-medium">Chỉnh nhanh / chậm (± phút)</label>
                  <div className="flex items-center gap-2">
                    <input
                      type="number"
                      value={offsetMinutes}
                      onChange={(e) => setOffsetMinutes(Number(e.target.value) || 0)}
                      className="w-24 px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                    />
                    <div className="flex gap-1">
                      {[-5, -1, 0, 1, 5].map((delta) => (
                        <button
                          key={delta}
                          type="button"
                          onClick={() => setOffsetMinutes((v) => (delta === 0 ? 0 : v + delta))}
                          className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 font-mono"
                        >
                          {delta > 0 ? `+${delta}` : delta === 0 ? '0' : delta}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>

                <div className="p-2.5 rounded-lg bg-accent-soft border border-accent/20">
                  <div className="text-[11px] text-slate-500 dark:text-slate-400">Thời gian sẽ ghi xuống MCC:</div>
                  <div className="font-mono font-bold text-sm text-accent mt-0.5">{previewSyncDate}</div>
                </div>

                <div className="flex justify-end gap-2 pt-1">
                  <button
                    type="button"
                    onClick={() => setUtilityDevice(null)}
                    className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
                  >
                    Đóng
                  </button>
                  <button
                    type="submit"
                    disabled={syncingTime}
                    className="px-4 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white font-semibold disabled:opacity-50"
                  >
                    {syncingTime ? 'Đang đồng bộ...' : 'Đồng bộ ngay'}
                  </button>
                </div>
              </form>
            ) : (
              <div className="space-y-3">
                <div className="p-3 rounded-lg border border-amber-200 dark:border-amber-900/60 bg-amber-50/70 dark:bg-amber-950/20 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <div>
                      <div className="font-bold text-slate-900 dark:text-slate-100">Khởi động lại MCC</div>
                      <p className="text-[11px] text-slate-600 dark:text-slate-400 mt-0.5">
                        Gửi lệnh khởi động lại máy chấm công từ xa khi thiết bị bị treo hoặc cần áp dụng cấu hình.
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        const target = utilityDevice;
                        setUtilityDevice(null);
                        setConfirmAction({
                          title: 'Khởi động lại MCC',
                          message: `Bạn có chắc muốn gửi lệnh khởi động lại máy "${target.name}"?`,
                          onConfirm: async () => {
                            await apiFetch(`/devices/${target.id}/reboot`, { method: 'POST' });
                            pushToast('Đã gửi lệnh khởi động lại MCC', 'success');
                          },
                        });
                      }}
                      className="shrink-0 inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-amber-600 hover:bg-amber-700 text-white font-semibold"
                    >
                      <RotateCw className="h-3.5 w-3.5" /> Khởi động lại
                    </button>
                  </div>
                </div>

                <div className="p-3 rounded-lg border border-orange-200 dark:border-orange-900/60 bg-orange-50/70 dark:bg-orange-950/20 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <div>
                      <div className="font-bold text-slate-900 dark:text-slate-100">Xóa dữ liệu chấm công</div>
                      <p className="text-[11px] text-slate-600 dark:text-slate-400 mt-0.5">
                        Xóa toàn bộ log chấm công đang lưu trên bộ nhớ máy (nên Tải công hoặc Backup .dat trước).
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        const target = utilityDevice;
                        setUtilityDevice(null);
                        setConfirmAction({
                          title: 'Xóa dữ liệu chấm công trên MCC',
                          message: `CẢNH BÁO: Toàn bộ dữ liệu chấm công trên bộ nhớ máy "${target.name}" sẽ bị xóa vĩnh viễn!`,
                          onConfirm: async () => {
                            await apiFetch(`/devices/${target.id}/clear-logs`, { method: 'POST' });
                            pushToast('Đã xóa dữ liệu chấm công trên MCC', 'success');
                          },
                        });
                      }}
                      className="shrink-0 inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-orange-600 hover:bg-orange-700 text-white font-semibold"
                    >
                      <Eraser className="h-3.5 w-3.5" /> Xóa log công
                    </button>
                  </div>
                </div>

                <div className="p-3 rounded-lg border border-rose-200 dark:border-rose-900/60 bg-rose-50/70 dark:bg-rose-950/20 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <div>
                      <div className="font-bold text-slate-900 dark:text-slate-100">Xóa quản lý (Admin MCC)</div>
                      <p className="text-[11px] text-slate-600 dark:text-slate-400 mt-0.5">
                        Gỡ toàn bộ quyền quản trị viên trên máy chấm công để mở khóa menu trực tiếp trên thiết bị.
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        const target = utilityDevice;
                        setUtilityDevice(null);
                        setConfirmAction({
                          title: 'Xóa quyền quản lý trên MCC',
                          message: `Xác nhận gỡ toàn bộ quyền quản lý (Admin) đang cài đặt trên máy "${target.name}"?`,
                          onConfirm: async () => {
                            await apiFetch(`/devices/${target.id}/clear-admins`, { method: 'POST' });
                            pushToast('Đã xóa quyền quản lý trên MCC', 'success');
                          },
                        });
                      }}
                      className="shrink-0 inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-rose-600 hover:bg-rose-700 text-white font-semibold"
                    >
                      <ShieldOff className="h-3.5 w-3.5" /> Xóa quản lý
                    </button>
                  </div>
                </div>

                <div className="flex justify-end pt-1">
                  <button
                    type="button"
                    onClick={() => setUtilityDevice(null)}
                    className="px-4 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 font-medium"
                  >
                    Đóng
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* Modal Scan MCC trên mạng LAN */}
      {scanOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleScan}
            className="w-full max-w-lg bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3.5 shadow-xl text-xs"
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-bold text-base">
                <Radar className="h-4 w-4 text-accent" />
                <span>Scan Máy chấm công trong mạng LAN</span>
              </div>
              <button
                type="button"
                onClick={() => setScanOpen(false)}
                className="text-slate-400 hover:text-slate-600"
              >
                ✕
              </button>
            </div>

            <div className="flex gap-4">
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  name="scanMode"
                  checked={scanMode === 'auto'}
                  disabled={subnets.length === 0}
                  onChange={() => {
                    setScanMode('auto');
                    if (subnets[0]) setScanPrefix(subnets[0].subnet_prefix);
                  }}
                />
                <span>Tự động nhận diện mạng ({subnets.length} card)</span>
              </label>
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  name="scanMode"
                  checked={scanMode === 'manual'}
                  onChange={() => setScanMode('manual')}
                />
                <span>Nhập dải mạng thủ công</span>
              </label>
            </div>

            {scanMode === 'auto' && subnets.length > 0 ? (
              <div>
                <label className="block font-medium mb-1">Chọn dải mạng LAN</label>
                <select
                  value={scanPrefix}
                  onChange={(e) => setScanPrefix(e.target.value)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  {subnets.map((s, idx) => (
                    <option key={idx} value={s.subnet_prefix}>
                      {s.interface_name}: {s.subnet_prefix}.0/24 (IP máy chủ: {s.local_ip})
                    </option>
                  ))}
                </select>
              </div>
            ) : (
              <div>
                <label className="block font-medium mb-1">Dải mạng (3 octet đầu)</label>
                <input
                  value={scanPrefix}
                  onChange={(e) => setScanPrefix(e.target.value)}
                  placeholder="VD: 192.168.1"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
            )}

            <div className="grid grid-cols-4 gap-2">
              <div>
                <label className="block font-medium mb-1">Từ IP</label>
                <input
                  type="number"
                  min={1}
                  max={254}
                  value={scanStart}
                  onChange={(e) => setScanStart(e.target.value)}
                  className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Đến IP</label>
                <input
                  type="number"
                  min={1}
                  max={254}
                  value={scanEnd}
                  onChange={(e) => setScanEnd(e.target.value)}
                  className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Port</label>
                <input
                  type="number"
                  value={scanPort}
                  onChange={(e) => setScanPort(e.target.value)}
                  className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Giao thức</label>
                <select
                  value={scanDriver}
                  onChange={(e) => {
                    const v = e.target.value as 'zkteco_tcp' | 'hikvision_isapi';
                    setScanDriver(v);
                    setScanPort(v === 'hikvision_isapi' ? '80' : '4370');
                  }}
                  className="w-full px-2 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  <option value="zkteco_tcp">ZKTeco</option>
                  <option value="hikvision_isapi">Hikvision</option>
                </select>
              </div>
            </div>

            <div className="max-h-48 overflow-y-auto thin-scroll border border-slate-200 dark:border-slate-800 rounded-lg divide-y divide-slate-100 dark:divide-slate-800">
              {scanning ? (
                <div className="p-4 text-center text-slate-400">Đang quét dải {scanPrefix}.{scanStart}–{scanEnd}:{scanPort}...</div>
              ) : scannedList.length === 0 ? (
                <div className="p-4 text-center text-slate-400">Chưa có kết quả. Bấm "Bắt đầu quét" để tìm MCC.</div>
              ) : (
                scannedList.map((item) => (
                  <div key={item.ip_address} className="p-2.5 flex items-center justify-between">
                    <div className="font-mono">
                      <span className="font-semibold">{item.ip_address}:{item.port}</span>
                      <span className="text-slate-400 ml-2">({item.driver_type})</span>
                    </div>
                    {item.already_added ? (
                      <span className="text-[11px] text-emerald-600 font-semibold">Đã có trong hệ thống</span>
                    ) : (
                      <button
                        type="button"
                        onClick={() => handleAddFromScan(item)}
                        className="px-2.5 py-1 rounded bg-accent text-white text-[11px] font-semibold"
                      >
                        + Thêm máy
                      </button>
                    )}
                  </div>
                ))
              )}
            </div>

            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setScanOpen(false)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Đóng
              </button>
              <button
                type="submit"
                disabled={scanning}
                className="px-4 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white font-semibold disabled:opacity-50"
              >
                {scanning ? 'Đang quét...' : 'Bắt đầu quét'}
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Modal Thông tin chi tiết Máy chấm công */}
      {infoTarget && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <div className="w-full max-w-lg bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-4 shadow-xl text-xs">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-bold text-base">
                <Info className="h-4 w-4 text-accent" />
                <span>Thông tin Máy chấm công: {infoTarget.name}</span>
              </div>
              <button
                type="button"
                onClick={() => setInfoTarget(null)}
                className="text-slate-400 hover:text-slate-600"
              >
                ✕
              </button>
            </div>

            {loadingInfo ? (
              <div className="py-8 text-center text-slate-500">Đang tải thông số trực tiếp từ máy chấm công...</div>
            ) : infoError ? (
              <div className="p-3 rounded-lg bg-rose-50 dark:bg-rose-950/40 border border-rose-200 dark:border-rose-800 text-rose-700 dark:text-rose-300">
                {infoError}
              </div>
            ) : deviceInfo ? (
              <div className="space-y-3">
                <div className="grid grid-cols-2 gap-2.5">
                  <div className="p-2.5 rounded-lg bg-slate-50 dark:bg-slate-800/60">
                    <div className="text-[11px] text-slate-500">Tên máy / Mã</div>
                    <div className="font-semibold mt-0.5">{deviceInfo.name} ({deviceInfo.device_code})</div>
                  </div>
                  <div className="p-2.5 rounded-lg bg-slate-50 dark:bg-slate-800/60">
                    <div className="text-[11px] text-slate-500">Loại máy / Firmware</div>
                    <div className="font-semibold mt-0.5">{deviceInfo.device_model}</div>
                    {deviceInfo.firmware && (
                      <div className="text-[10px] text-slate-400">{deviceInfo.firmware}</div>
                    )}
                  </div>
                  <div className="p-2.5 rounded-lg bg-slate-50 dark:bg-slate-800/60">
                    <div className="text-[11px] text-slate-500">Màn hình</div>
                    <div className="font-semibold mt-0.5">{deviceInfo.screen_info}</div>
                  </div>
                  <div className="p-2.5 rounded-lg bg-slate-50 dark:bg-slate-800/60">
                    <div className="text-[11px] text-slate-500">Địa chỉ IP : Port</div>
                    <div className="font-mono font-semibold mt-0.5">{deviceInfo.ip_address}:{deviceInfo.port}</div>
                  </div>
                  <div className="p-2.5 rounded-lg bg-slate-50 dark:bg-slate-800/60">
                    <div className="text-[11px] text-slate-500">Địa chỉ MAC</div>
                    <div className="font-mono font-semibold mt-0.5">{deviceInfo.mac_address || '—'}</div>
                  </div>
                  <div className="p-2.5 rounded-lg bg-slate-50 dark:bg-slate-800/60">
                    <div className="text-[11px] text-slate-500">Serial Number (SN)</div>
                    <div className="font-mono font-semibold mt-0.5">{deviceInfo.serial_number || '—'}</div>
                  </div>
                  <div className="p-2.5 rounded-lg bg-accent-soft border border-accent/20 col-span-2 flex items-center justify-between">
                    <div>
                      <div className="text-[11px] text-slate-500 dark:text-slate-400">Thời gian hiện tại trên MCC</div>
                      <div className="font-mono font-bold text-sm text-accent mt-0.5">
                        {deviceInfo.device_time || 'Không đọc được thời gian MCC'}
                      </div>
                    </div>
                    <Clock className="h-5 w-5 text-accent opacity-80" />
                  </div>
                </div>

                <div className="grid grid-cols-3 gap-2.5">
                  <div className="p-2.5 rounded-lg border border-slate-200 dark:border-slate-800">
                    <div className="text-[11px] text-slate-500">Số lượng User</div>
                    <div className="text-sm font-bold text-accent mt-0.5">
                      {deviceInfo.user_count.toLocaleString('vi-VN')}
                      {deviceInfo.user_capacity > 0 && deviceInfo.user_capacity >= deviceInfo.user_count && (
                        <span className="text-[11px] font-normal text-slate-400">
                          {' '}/ {deviceInfo.user_capacity.toLocaleString('vi-VN')}
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="p-2.5 rounded-lg border border-slate-200 dark:border-slate-800">
                    <div className="text-[11px] text-slate-500">Số lượng Vân tay</div>
                    <div className="text-sm font-bold text-accent mt-0.5">
                      {deviceInfo.fingerprint_count.toLocaleString('vi-VN')}
                      {deviceInfo.fingerprint_capacity > 0 && deviceInfo.fingerprint_capacity >= deviceInfo.fingerprint_count && (
                        <span className="text-[11px] font-normal text-slate-400">
                          {' '}/ {deviceInfo.fingerprint_capacity.toLocaleString('vi-VN')}
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="p-2.5 rounded-lg border border-slate-200 dark:border-slate-800">
                    <div className="text-[11px] text-slate-500">Data / Tổng</div>
                    <div className="text-sm font-bold text-accent mt-0.5">
                      {deviceInfo.attendance_log_count.toLocaleString('vi-VN')}
                      {deviceInfo.attendance_log_capacity > 0 && deviceInfo.attendance_log_capacity >= deviceInfo.attendance_log_count && (
                        <span className="text-[11px] font-normal text-slate-400">
                          {' '}/ {deviceInfo.attendance_log_capacity.toLocaleString('vi-VN')}
                        </span>
                      )}
                    </div>
                  </div>
                </div>

                {deviceInfo.attendance_log_capacity > 0 && deviceInfo.attendance_log_capacity >= deviceInfo.attendance_log_count && (
                  <div className="space-y-1">
                    <div className="flex justify-between text-[11px] text-slate-500">
                      <span>Dung lượng bộ nhớ chấm công đã dùng</span>
                      <span className="font-mono">
                        {Math.round((deviceInfo.attendance_log_count / deviceInfo.attendance_log_capacity) * 100)}%
                      </span>
                    </div>
                    <div className="w-full h-2 rounded-full bg-slate-200 dark:bg-slate-800 overflow-hidden">
                      <div
                        className="h-full bg-accent transition-all"
                        style={{
                          width: `${Math.min(
                            100,
                            Math.round((deviceInfo.attendance_log_count / deviceInfo.attendance_log_capacity) * 100)
                          )}%`,
                        }}
                      />
                    </div>
                  </div>
                )}
              </div>
            ) : null}

            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => openDeviceInfoModal(infoTarget)}
                disabled={loadingInfo}
                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 disabled:opacity-50"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loadingInfo ? 'animate-spin' : ''}`} /> Tải lại
              </button>
              <button
                type="button"
                onClick={() => setInfoTarget(null)}
                className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold"
              >
                Đóng
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Modal Sao lưu .dat (tách riêng Data chấm công và User & Vân tay) */}
      {backupTarget && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <div className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-4 shadow-xl text-xs">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 font-bold text-base">
                <FileDown className="h-4 w-4 text-accent" />
                <span>Sao lưu .dat: {backupTarget.name}</span>
              </div>
              <button
                type="button"
                onClick={() => !backingUpKind && setBackupTarget(null)}
                className="text-slate-400 hover:text-slate-600"
              >
                ✕
              </button>
            </div>

            <p className="text-[11px] text-slate-500 dark:text-slate-400">
              Chọn loại dữ liệu muốn trích xuất ra file <code>.dat</code> để lưu trữ hoặc chép vào USB nạp lên máy chấm công.
            </p>

            <div className="space-y-2.5">
              <div className="p-3 rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-800/40 flex items-center justify-between gap-3">
                <div>
                  <div className="font-bold text-slate-900 dark:text-slate-100">Data chấm công</div>
                  <div className="text-[11px] text-slate-500 mt-0.5">
                    Xuất toàn bộ dữ liệu quẹt thẻ/vân tay ({backupTarget.device_code}_attlog.dat)
                  </div>
                </div>
                <button
                  type="button"
                  disabled={backingUpKind !== null}
                  onClick={() => handleBackupDat(backupTarget, 'attlog')}
                  className="shrink-0 inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white font-semibold disabled:opacity-50"
                >
                  {backingUpKind === 'attlog' ? (
                    <RefreshCw className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <Download className="h-3.5 w-3.5" />
                  )}
                  Tải Data
                </button>
              </div>

              <div className="p-3 rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-800/40 flex items-center justify-between gap-3">
                <div>
                  <div className="font-bold text-slate-900 dark:text-slate-100">User &amp; Vân tay</div>
                  <div className="text-[11px] text-slate-500 mt-0.5">
                    Xuất danh sách nhân viên và mẫu vân tay ({backupTarget.device_code}_user_finger.dat)
                  </div>
                </div>
                <button
                  type="button"
                  disabled={backingUpKind !== null}
                  onClick={() => handleBackupDat(backupTarget, 'user_finger')}
                  className="shrink-0 inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-accent text-accent hover:bg-accent-soft font-semibold disabled:opacity-50"
                >
                  {backingUpKind === 'user_finger' ? (
                    <RefreshCw className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <FileDown className="h-3.5 w-3.5" />
                  )}
                  Tải User + Vân tay
                </button>
              </div>
            </div>

            <div className="flex justify-end pt-1">
              <button
                type="button"
                disabled={backingUpKind !== null}
                onClick={() => setBackupTarget(null)}
                className="px-4 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 font-medium disabled:opacity-50"
              >
                Đóng
              </button>
            </div>
          </div>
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
