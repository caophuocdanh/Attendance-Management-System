import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  Clock,
  Download,
  Eye,
  EyeOff,
  Fingerprint,
  KeyRound,
  Pencil,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Shield,
  Trash2,
  Upload,
  UserCheck,
  X,
} from 'lucide-react';
import { apiFetch, apiFetchPaginated, getAccessToken, UserProfile } from '../../lib/api';
import { formatDateTimeVN } from '../../lib/dateTime';
import { useToast } from '../../app/ToastProvider';
import { DepartmentItem } from '../departments/DepartmentsPage';
import { DeviceItem } from '../devices/DevicesPage';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';
import { ShiftItem } from '../attendance/AttendanceOpsPanels';

export interface EmployeeItem {
  id: string;
  employee_code: string;
  enroll_id: number;
  full_name: string;
  mcc_name?: string | null;
  mcc_password?: string | null;
  department_id?: string | null;
  department_name?: string | null;
  position?: string | null;
  default_shift_id?: string | null;
  phone?: string | null;
  email?: string | null;
  status: string;
  joined_at?: string | null;
  annual_leave_balance: number;
  card_number?: string | null;
  fingerprint_count: number;
  has_face: boolean;
  privilege?: string;
  deleted_at?: string | null;
  mcc_deleted_at?: string | null;
  created_at: string;
}

interface EmployeeDetail {
  employee: EmployeeItem;
  biometrics: {
    card_number?: string | null;
    fingerprint_count: number;
    has_face: boolean;
    privilege: string;
    updated_at?: string | null;
  };
  history: {
    id: string;
    change_type: string;
    old_value?: string | null;
    new_value?: string | null;
    effective_date: string;
    created_at: string;
  }[];
}

const STATUS_LABELS: Record<string, string> = {
  active: 'Đang làm việc',
  probation: 'Thử việc',
  maternity: 'Nghỉ thai sản',
  resigned: 'Đã nghỉ việc',
};

export const EmployeesPage: React.FC<{ user: UserProfile }> = ({ user }) => {
  const { pushToast } = useToast();
  const canManageMccPassword = user.role === 'admin' || user.role === 'manager';
  const [revealedPwIds, setRevealedPwIds] = useState<Record<string, boolean>>({});
  const csvInputRef = useRef<HTMLInputElement>(null);

  const [tab, setTab] = useState<'active' | 'trash'>('active');
  const [employees, setEmployees] = useState<EmployeeItem[]>([]);
  const [departments, setDepartments] = useState<DepartmentItem[]>([]);
  const [shifts, setShifts] = useState<ShiftItem[]>([]);
  const [devices, setDevices] = useState<DeviceItem[]>([]);
  const [loading, setLoading] = useState(true);

  const [search, setSearch] = useState('');
  const [deptFilter, setDeptFilter] = useState('');
  const [statusFilter, setStatusFilter] = useState('');
  const [bioFilter, setBioFilter] = useState('');
  const [privilegeFilter, setPrivilegeFilter] = useState('');
  const [shiftFilter, setShiftFilter] = useState('');
  const [page, setPage] = useState(1);
  const [limit, setLimit] = useState(50);
  const [total, setTotal] = useState(0);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);

  // Modal Thêm NV
  const [createOpen, setCreateOpen] = useState(false);
  const [fCode, setFCode] = useState('');
  const [fEnroll, setFEnroll] = useState('');
  const [fName, setFName] = useState('');
  const [fMccName, setFMccName] = useState('');
  const [fMccPassword, setFMccPassword] = useState('');
  const [fDept, setFDept] = useState('');
  const [fPos, setFPos] = useState('');
  const [fPhone, setFPhone] = useState('');
  const [fCard, setFCard] = useState('');

  // Drawer Chi tiết 4 Tab
  const [detail, setDetail] = useState<EmployeeDetail | null>(null);
  const [drawerTab, setDrawerTab] = useState<'basic' | 'attendance' | 'bio' | 'history'>('basic');
  const [editCode, setEditCode] = useState('');
  const [editEnroll, setEditEnroll] = useState('');
  const [editName, setEditName] = useState('');
  const [editMccName, setEditMccName] = useState('');
  const [editMccPassword, setEditMccPassword] = useState('');
  const [editDept, setEditDept] = useState('');
  const [editShift, setEditShift] = useState('');
  const [editPos, setEditPos] = useState('');
  const [editStatus, setEditStatus] = useState('active');
  const [editPhone, setEditPhone] = useState('');
  const [editEmail, setEditEmail] = useState('');
  const [editJoinedAt, setEditJoinedAt] = useState('');
  const [editCard, setEditCard] = useState('');
  const [editFpCount, setEditFpCount] = useState('0');
  const [editHasFace, setEditHasFace] = useState(false);
  const [editPrivilege, setEditPrivilege] = useState<'user' | 'admin'>('user');
  const [editLeave, setEditLeave] = useState('12');
  const [pushDeviceId, setPushDeviceId] = useState('');

  // Modal Đồng bộ 2 chiều MCC
  const [syncOpen, setSyncOpen] = useState(false);
  const [syncDeviceId, setSyncDeviceId] = useState('');
  const [syncDirection, setSyncDirection] = useState<'pull' | 'push'>('pull');
  const [syncConflict, setSyncConflict] = useState<'skip' | 'overwrite'>('skip');
  const [syncing, setSyncing] = useState(false);

  // Modal Xóa hẳn trên MCC (Trash)
  const [purgeOpen, setPurgeOpen] = useState(false);
  const [purgeDeviceIds, setPurgeDeviceIds] = useState<string[]>([]);

  // Bulk Action target
  const [bulkDeptId, setBulkDeptId] = useState('');
  const [bulkShiftId, setBulkShiftId] = useState('');
  const [bulkStatus, setBulkStatus] = useState('active');
  const [bulkDeviceId, setBulkDeviceId] = useState('');

  // Modal Phân ca nâng cao cho các nhân viên đang chọn
  const [advShiftOpen, setAdvShiftOpen] = useState(false);
  const [advShiftId, setAdvShiftId] = useState('');
  const [advType, setAdvType] = useState<'weekday' | 'date_range'>('weekday');
  const [advWeekdays, setAdvWeekdays] = useState<number[]>([1, 2, 3, 4, 5]);
  const [advDateFrom, setAdvDateFrom] = useState('');
  const [advDateTo, setAdvDateTo] = useState('');
  const [advSaving, setAdvSaving] = useState(false);

  // Modal Gán ca nhanh hàng loạt
  const [quickShiftOpen, setQuickShiftOpen] = useState(false);
  const [quickShiftScope, setQuickShiftScope] = useState<'selected' | 'unassigned' | 'department' | 'all'>('unassigned');
  const [quickShiftDeptId, setQuickShiftDeptId] = useState('');
  const [quickShiftId, setQuickShiftId] = useState('');
  const [quickShiftSaving, setQuickShiftSaving] = useState(false);

  const loadAll = useCallback(async () => {
    setLoading(true);
    try {
      const qs = new URLSearchParams();
      if (search.trim()) qs.set('search', search.trim());
      if (deptFilter) qs.set('department_id', deptFilter);
      if (statusFilter) qs.set('status', statusFilter);
      if (bioFilter) qs.set('has_biometric', bioFilter);
      if (privilegeFilter) qs.set('privilege', privilegeFilter);
      if (shiftFilter) qs.set('default_shift_id', shiftFilter);
      qs.set('page', String(page));
      qs.set('limit', String(limit));

      const endpoint = tab === 'trash' ? `/employees/trash?${qs}` : `/employees?${qs}`;
      const [empRes, deptList, devList, shiftList] = await Promise.all([
        apiFetchPaginated<EmployeeItem[]>(endpoint),
        apiFetch<DepartmentItem[]>('/departments'),
        apiFetch<DeviceItem[]>('/devices'),
        apiFetch<ShiftItem[]>('/shifts').catch(() => []),
      ]);
      setEmployees(empRes.data);
      setTotal(empRes.meta.total);
      setDepartments(deptList);
      setDevices(devList);
      setShifts(shiftList);
      if (devList.length > 0 && !syncDeviceId) setSyncDeviceId(devList[0].id);
      if (devList.length > 0 && !bulkDeviceId) setBulkDeviceId(devList[0].id);
      setSelectedIds([]);
    } catch (err) {
      pushToast('Không tải được danh sách nhân viên', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [tab, search, deptFilter, statusFilter, bioFilter, privilegeFilter, shiftFilter, page, limit, pushToast, syncDeviceId, bulkDeviceId]);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  const {
    sortedRows: sortedEmployees,
    sortState,
    toggleSort,
  } = useTableSort(employees, {
    enroll_id: (e) => e.enroll_id,
    full_name: (e) => e.full_name,
    department: (e) => e.department_name || '',
    privilege: (e) => e.privilege ?? 0,
    biometric: (e) => (e.fingerprint_count ?? 0) + (e.has_face ? 100 : 0) + (e.card_number ? 10 : 0),
    status: (e) => e.status,
  });

  const toggleSelect = (id: string) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const toggleSelectAll = () => {
    if (selectedIds.length === employees.length) setSelectedIds([]);
    else setSelectedIds(employees.map((e) => e.id));
  };

  const openDrawer = async (emp: EmployeeItem) => {
    try {
      const d = await apiFetch<EmployeeDetail>(`/employees/${emp.id}`);
      setDetail(d);
      setDrawerTab('basic');
      setEditCode(d.employee.employee_code);
      setEditEnroll(String(d.employee.enroll_id));
      setEditName(d.employee.full_name);
      setEditMccName(d.employee.mcc_name || '');
      setEditMccPassword(d.employee.mcc_password || '');
      setEditDept(d.employee.department_id || '');
      setEditShift(d.employee.default_shift_id || '');
      setEditPos(d.employee.position || '');
      setEditStatus(d.employee.status);
      setEditPhone(d.employee.phone || '');
      setEditEmail(d.employee.email || '');
      setEditJoinedAt(d.employee.joined_at ? d.employee.joined_at.slice(0, 10) : '');
      setEditCard(d.biometrics.card_number || '');
      setEditFpCount(String(d.biometrics.fingerprint_count ?? 0));
      setEditHasFace(Boolean(d.biometrics.has_face));
      setEditPrivilege(d.biometrics.privilege === 'admin' ? 'admin' : 'user');
      setEditLeave(String(d.employee.annual_leave_balance));
      if (devices.length > 0 && !pushDeviceId) setPushDeviceId(devices[0].id);
    } catch (err) {
      pushToast('Không mở được hồ sơ NV', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!fCode.trim() || !fName.trim() || !Number(fEnroll)) {
      pushToast('Vui lòng nhập Mã NV, Enroll ID (> 0) và Họ tên', 'warning');
      return;
    }
    try {
      await apiFetch('/employees', {
        method: 'POST',
        body: JSON.stringify({
          employee_code: fCode.trim(),
          enroll_id: Number(fEnroll),
          full_name: fName.trim(),
          mcc_name: fMccName.trim() || null,
          ...(canManageMccPassword ? { mcc_password: fMccPassword.trim() || null } : {}),
          department_id: fDept || null,
          position: fPos.trim() || null,
          phone: fPhone.trim() || null,
          card_number: fCard.trim() || null,
        }),
      });
      pushToast('Đã thêm nhân viên mới', 'success');
      setCreateOpen(false);
      setFCode('');
      setFEnroll('');
      setFName('');
      setFMccName('');
      setFMccPassword('');
      await loadAll();
    } catch (err) {
      pushToast('Thêm nhân viên thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const saveEmployeeDrawer = async (pushToMcc: boolean) => {
    if (!detail) return;
    if (!editCode.trim() || !editName.trim() || !Number(editEnroll) || Number(editEnroll) <= 0) {
      pushToast('Vui lòng nhập hợp lệ Mã NV, Enroll ID (> 0) và Họ tên', 'warning');
      return;
    }
    try {
      await apiFetch(`/employees/${detail.employee.id}`, {
        method: 'PUT',
        body: JSON.stringify({
          employee_code: editCode.trim(),
          enroll_id: Number(editEnroll),
          full_name: editName.trim(),
          mcc_name: editMccName.trim(),
          ...(canManageMccPassword ? { mcc_password: editMccPassword.trim() } : {}),
          department_id: editDept,
          default_shift_id: editShift,
          position: editPos.trim(),
          status: editStatus,
          phone: editPhone.trim(),
          email: editEmail.trim(),
          joined_at: editJoinedAt.trim(),
          card_number: editCard.trim(),
          fingerprint_count: Math.max(0, Number(editFpCount) || 0),
          has_face: editHasFace,
          privilege: editPrivilege,
          annual_leave_balance: Number(editLeave) || 12,
        }),
      });
      if (pushToMcc && pushDeviceId) {
        await apiFetch('/employees/bulk-action', {
          method: 'POST',
          body: JSON.stringify({
            employee_ids: [detail.employee.id],
            action: 'sync_to_device',
            device_id: pushDeviceId,
          }),
        });
        pushToast('Đã lưu hồ sơ & đẩy Tên trên MCC xuống thiết bị', 'success');
      } else {
        pushToast('Đã cập nhật hồ sơ nhân viên', 'success');
      }
      setDetail(null);
      await loadAll();
    } catch (err) {
      pushToast('Cập nhật thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleUpdateDrawer = async (e: React.FormEvent) => {
    e.preventDefault();
    await saveEmployeeDrawer(false);
  };

  const handleBulkAction = async (action: string) => {
    if (selectedIds.length === 0) return;
    if (action === 'assign_shift' && !bulkShiftId) {
      pushToast('Vui lòng chọn ca mặc định trước khi áp dụng', 'warning');
      return;
    }
    try {
      await apiFetch('/employees/bulk-action', {
        method: 'POST',
        body: JSON.stringify({
          employee_ids: selectedIds,
          action,
          department_id: action === 'assign_department' ? bulkDeptId : null,
          shift_id: action === 'assign_shift' ? bulkShiftId : null,
          status: action === 'change_status' ? bulkStatus : null,
          device_id: action === 'sync_to_device' ? bulkDeviceId : null,
        }),
      });
      pushToast('Đã thực hiện thao tác hàng loạt', 'success');
      await loadAll();
    } catch (err) {
      pushToast('Thao tác thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleQuickAssignShift = async (e: React.FormEvent) => {
    e.preventDefault();
    if (quickShiftScope === 'selected' && selectedIds.length === 0) {
      pushToast('Chưa chọn nhân viên nào trong danh sách', 'warning');
      return;
    }
    if (quickShiftScope === 'department' && !quickShiftDeptId) {
      pushToast('Vui lòng chọn phòng ban cần gán ca', 'warning');
      return;
    }
    setQuickShiftSaving(true);
    try {
      const res = await apiFetch<{ updated: number }>('/employees/bulk-action', {
        method: 'POST',
        body: JSON.stringify({
          employee_ids: quickShiftScope === 'selected' ? selectedIds : [],
          action: 'assign_shift',
          department_id: quickShiftScope === 'department' ? quickShiftDeptId : null,
          shift_id: quickShiftId || '',
          only_unassigned: quickShiftScope === 'unassigned',
        }),
      });
      pushToast(`Đã cập nhật ca cho ${res.updated} nhân viên`, 'success');
      setQuickShiftOpen(false);
      await loadAll();
    } catch (err) {
      pushToast('Gán ca nhanh thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setQuickShiftSaving(false);
    }
  };

  const handleBulkSoftDelete = async () => {
    if (selectedIds.length === 0) return;
    try {
      await apiFetch('/employees/bulk-delete', {
        method: 'POST',
        body: JSON.stringify({ employee_ids: selectedIds }),
      });
      pushToast(`Đã chuyển ${selectedIds.length} nhân viên vào Thùng rác MCC`, 'success');
      await loadAll();
    } catch (err) {
      pushToast('Xóa thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleRestoreTrash = async () => {
    if (selectedIds.length === 0) return;
    try {
      await apiFetch('/employees/trash/restore', {
        method: 'POST',
        body: JSON.stringify({ employee_ids: selectedIds }),
      });
      pushToast(`Đã khôi phục ${selectedIds.length} nhân viên`, 'success');
      await loadAll();
    } catch (err) {
      pushToast('Khôi phục thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handlePurgeMcc = async () => {
    if (selectedIds.length === 0 || purgeDeviceIds.length === 0) {
      pushToast('Vui lòng chọn ít nhất 1 máy chấm công', 'warning');
      return;
    }
    try {
      const res = await apiFetch<{ purged_count: number; errors: string[] }>('/employees/trash/purge-mcc', {
        method: 'POST',
        body: JSON.stringify({ employee_ids: selectedIds, device_ids: purgeDeviceIds }),
      });
      pushToast(
        'Đã xóa user trên MCC',
        res.errors.length > 0 ? 'warning' : 'success',
        `Đã xóa: ${res.purged_count} | Lỗi: ${res.errors.length}`
      );
      setPurgeOpen(false);
      await loadAll();
    } catch (err) {
      pushToast('Xóa trên MCC thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleSyncDevices = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!syncDeviceId) return;
    setSyncing(true);
    try {
      const res = await apiFetch<{
        direction: string;
        total: number;
        added?: number;
        updated?: number;
        skipped?: number;
        pushed?: number;
      }>(`/devices/${syncDeviceId}/sync-employees`, {
        method: 'POST',
        body: JSON.stringify({ direction: syncDirection, conflict: syncConflict }),
      });
      if (res.direction === 'pull') {
        pushToast(
          'Tải nhân viên từ MCC thành công',
          'success',
          `Tổng ${res.total} | Mới ${res.added || 0} | Cập nhật ${res.updated || 0} | Bỏ qua ${res.skipped || 0}`
        );
      } else {
        pushToast('Đẩy nhân viên lên MCC thành công', 'success', `Đã đẩy ${res.pushed || 0}/${res.total}`);
      }
      setSyncOpen(false);
      await loadAll();
    } catch (err) {
      pushToast('Đồng bộ nhân viên thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setSyncing(false);
    }
  };

  const handleImportCsv = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    const token = getAccessToken();
    const form = new FormData();
    form.append('file', file);
    try {
      const resp = await fetch('/api/v1/employees/import', {
        method: 'POST',
        headers: token ? { Authorization: `Bearer ${token}` } : {},
        body: form,
      });
      const json = await resp.json().catch(() => null);
      if (!resp.ok || !json?.success) throw new Error(json?.error?.message || 'Import lỗi');
      const r = json.data as { total: number; imported: number; skipped: number; errors: { row: number; message: string }[] };
      pushToast(
        `Import hoàn tất: ${r.imported}/${r.total}`,
        r.errors.length > 0 ? 'warning' : 'success',
        r.errors.length > 0 ? `Dòng ${r.errors[0].row}: ${r.errors[0].message}` : undefined
      );
      await loadAll();
    } catch (err) {
      pushToast('Import CSV thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  const handleExportCsv = async () => {
    const token = getAccessToken();
    const resp = await fetch('/api/v1/employees/export', {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    });
    if (!resp.ok) return;
    const blob = await resp.blob();
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'danh_sach_nhan_vien.csv';
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  };

  const handleDownloadTemplate = async () => {
    const token = getAccessToken();
    const resp = await fetch('/api/v1/employees/import-template', {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    });
    if (!resp.ok) {
      pushToast('Không tải được file mẫu CSV', 'error');
      return;
    }
    const blob = await resp.blob();
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'mau_import_nhan_vien.csv';
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  };

  const handleHardDeleteTrash = async () => {
    if (selectedIds.length === 0) return;
    if (!window.confirm(`Xóa vĩnh viễn ${selectedIds.length} nhân viên khỏi phần mềm? Hành động này không thể hoàn tác.`)) {
      return;
    }
    try {
      await apiFetch('/employees/trash/delete-permanent', {
        method: 'POST',
        body: JSON.stringify({ employee_ids: selectedIds }),
      });
      pushToast(`Đã xóa vĩnh viễn ${selectedIds.length} nhân viên khỏi DB`, 'success');
      await loadAll();
    } catch (err) {
      pushToast('Xóa vĩnh viễn thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold">Quản lý Nhân viên</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Hồ sơ nhân sự gắn Enroll ID, sinh trắc học, đồng bộ 2 chiều và Thùng rác MCC
          </p>
        </div>
        <div className="flex items-center gap-2 flex-wrap">
          <button
            onClick={() => {
              setQuickShiftScope(selectedIds.length > 0 ? 'selected' : 'unassigned');
              setQuickShiftId(shifts[0]?.id || '');
              setQuickShiftOpen(true);
            }}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-indigo-500 text-indigo-600 dark:text-indigo-400 hover:bg-indigo-50 dark:hover:bg-indigo-950/30 text-xs font-semibold"
          >
            <Clock className="h-3.5 w-3.5" /> Gán ca nhanh
          </button>
          <button
            onClick={() => setSyncOpen(true)}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-accent text-accent hover:bg-accent-soft text-xs font-semibold"
          >
            <ArrowLeftRight className="h-3.5 w-3.5" /> Đồng bộ MCC
          </button>
          <input ref={csvInputRef} type="file" accept=".csv" className="hidden" onChange={handleImportCsv} />
          <button
            onClick={handleDownloadTemplate}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-xs font-medium"
            title="Tải file CSV mẫu để điền danh sách nhân viên"
          >
            <Download className="h-3.5 w-3.5" /> CSV mẫu
          </button>
          <button
            onClick={() => csvInputRef.current?.click()}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-xs font-medium"
          >
            <Upload className="h-3.5 w-3.5" /> Import CSV
          </button>
          <button
            onClick={handleExportCsv}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-xs font-medium"
          >
            <Download className="h-3.5 w-3.5" /> Export CSV
          </button>
          <button
            onClick={() => setCreateOpen(true)}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white text-xs font-semibold"
          >
            <Plus className="h-3.5 w-3.5" /> Thêm Nhân viên
          </button>
        </div>
      </div>

      {/* Tabs + Bộ lọc */}
      <div className="flex flex-wrap items-center justify-between gap-3 bg-white dark:bg-slate-900 p-3 rounded-xl border border-slate-200 dark:border-slate-800 text-xs">
        <div className="flex items-center gap-1 border-b border-transparent">
          <button
            onClick={() => {
              setTab('active');
              setPage(1);
            }}
            className={`px-3 py-1.5 rounded-lg font-semibold ${
              tab === 'active' ? 'bg-accent text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
            }`}
          >
            Danh sách nhân viên
          </button>
          <button
            onClick={() => {
              setTab('trash');
              setPage(1);
            }}
            className={`px-3 py-1.5 rounded-lg font-semibold ${
              tab === 'trash' ? 'bg-rose-600 text-white' : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
            }`}
          >
            Thùng rác MCC
          </button>
        </div>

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
          <select
            value={deptFilter}
            onChange={(e) => {
              setDeptFilter(e.target.value);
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
            value={statusFilter}
            onChange={(e) => {
              setStatusFilter(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value="">Tất cả trạng thái</option>
            <option value="active">Đang làm việc</option>
            <option value="probation">Thử việc</option>
            <option value="maternity">Nghỉ thai sản</option>
            <option value="resigned">Đã nghỉ việc</option>
          </select>
          <select
            value={bioFilter}
            onChange={(e) => {
              setBioFilter(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value="">Tất cả sinh trắc học</option>
            <option value="true">Đã có vân tay / thẻ / mặt</option>
            <option value="false">Chưa có sinh trắc học</option>
          </select>
          <select
            value={privilegeFilter}
            onChange={(e) => {
              setPrivilegeFilter(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value="">Tất cả quyền MCC</option>
            <option value="admin">Admin MCC</option>
            <option value="user">User MCC</option>
          </select>
          <select
            value={shiftFilter}
            onChange={(e) => {
              setShiftFilter(e.target.value);
              setPage(1);
            }}
            className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
          >
            <option value="">Tất cả ca làm việc</option>
            <option value="__none__">Chưa gán ca</option>
            {shifts.map((s) => (
              <option key={s.id} value={s.id}>{s.name}</option>
            ))}
          </select>
          {(search || deptFilter || statusFilter || bioFilter || privilegeFilter || shiftFilter) && (
            <button
              onClick={() => {
                setSearch('');
                setDeptFilter('');
                setStatusFilter('');
                setBioFilter('');
                setPrivilegeFilter('');
                setShiftFilter('');
                setPage(1);
              }}
              className="px-2.5 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-500"
            >
              Đặt lại lọc
            </button>
          )}
          <button
            onClick={loadAll}
            className="p-1.5 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
            title="Làm mới"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Bulk Actions Toolbar */}
      {selectedIds.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2 p-2.5 rounded-xl bg-accent-soft border border-accent/30 text-xs">
          <span className="font-semibold text-accent">Đã chọn {selectedIds.length} nhân viên</span>
          {tab === 'active' ? (
            <div className="flex flex-wrap items-center gap-2">
              <select
                value={bulkDeptId}
                onChange={(e) => setBulkDeptId(e.target.value)}
                className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="">-- Chuyển phòng ban --</option>
                {departments.map((d) => (
                  <option key={d.id} value={d.id}>{d.name}</option>
                ))}
              </select>
              <button
                onClick={() => handleBulkAction('assign_department')}
                className="px-2.5 py-1 rounded bg-slate-800 text-white font-medium"
              >
                Áp dụng PB
              </button>
              <select
                value={bulkShiftId}
                onChange={(e) => setBulkShiftId(e.target.value)}
                className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="">-- Gán ca mặc định --</option>
                {shifts.map((s) => (
                  <option key={s.id} value={s.id}>{s.name}</option>
                ))}
              </select>
              <button
                onClick={() => handleBulkAction('assign_shift')}
                className="px-2.5 py-1 rounded bg-slate-700 text-white font-medium"
              >
                Áp dụng Ca
              </button>
              <button
                onClick={() => {
                  if (!advShiftId && shifts.length > 0) setAdvShiftId(shifts[0].id);
                  setAdvShiftOpen(true);
                }}
                className="inline-flex items-center gap-1 px-2.5 py-1 rounded border border-indigo-500 text-indigo-600 dark:text-indigo-300 hover:bg-indigo-50 dark:hover:bg-indigo-950/40 font-medium"
              >
                <Clock className="h-3 w-3" /> Phân ca nâng cao
              </button>
              <select
                value={bulkStatus}
                onChange={(e) => setBulkStatus(e.target.value)}
                className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="active">Đang làm việc</option>
                <option value="probation">Thử việc</option>
                <option value="maternity">Nghỉ thai sản</option>
                <option value="resigned">Đã nghỉ việc</option>
              </select>
              <button
                onClick={() => handleBulkAction('change_status')}
                className="px-2.5 py-1 rounded bg-slate-700 text-white font-medium"
              >
                Đổi trạng thái
              </button>
              <select
                value={bulkDeviceId}
                onChange={(e) => setBulkDeviceId(e.target.value)}
                className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                {devices.map((d) => (
                  <option key={d.id} value={d.id}>{d.name}</option>
                ))}
              </select>
              <button
                onClick={() => handleBulkAction('sync_to_device')}
                className="px-2.5 py-1 rounded bg-accent text-white font-medium"
              >
                Đẩy xuống MCC
              </button>
              <button
                onClick={handleBulkSoftDelete}
                className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-rose-600 text-white font-medium"
              >
                <Trash2 className="h-3.5 w-3.5" /> Xóa (Thùng rác)
              </button>
            </div>
          ) : (
            <div className="flex items-center gap-2">
              <button
                onClick={handleRestoreTrash}
                className="inline-flex items-center gap-1 px-3 py-1 rounded bg-emerald-600 text-white font-medium"
              >
                <RotateCcw className="h-3.5 w-3.5" /> Khôi phục
              </button>
              <button
                onClick={() => {
                  setPurgeDeviceIds(devices.map((d) => d.id));
                  setPurgeOpen(true);
                }}
                className="inline-flex items-center gap-1 px-3 py-1 rounded bg-rose-600 text-white font-medium"
              >
                <Trash2 className="h-3.5 w-3.5" /> Xóa hẳn trên MCC
              </button>
              <button
                onClick={handleHardDeleteTrash}
                className="inline-flex items-center gap-1 px-3 py-1 rounded border border-rose-600 text-rose-600 hover:bg-rose-50 dark:hover:bg-rose-950/30 font-medium"
              >
                <Trash2 className="h-3.5 w-3.5" /> Xóa vĩnh viễn khỏi phần mềm
              </button>
            </div>
          )}
        </div>
      )}

      {/* Bảng nhân viên */}
      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
        <table className="w-full text-left border-collapse text-xs">
          <thead>
            <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
              <th className="p-3 w-8">
                <input
                  type="checkbox"
                  checked={employees.length > 0 && selectedIds.length === employees.length}
                  onChange={toggleSelectAll}
                />
              </th>
              <th className="p-3 w-12 text-center">STT</th>
              <SortableTh label="Enroll ID" sortKey="enroll_id" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Mã NV / Họ tên / Tên MCC" sortKey="full_name" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Phòng ban / Chức vụ / Ca" sortKey="department" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Quyền MCC" sortKey="privilege" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Sinh trắc học" sortKey="biometric" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Trạng thái" sortKey="status" sortState={sortState} onSort={toggleSort} />
              <th className="p-3 text-right">Thao tác</th>
            </tr>
          </thead>
          <tbody>
            {loading ? (
              <tr><td colSpan={9} className="p-6 text-center text-slate-400">Đang tải...</td></tr>
            ) : employees.length === 0 ? (
              <tr>
                <td colSpan={9} className="p-6 text-center text-slate-400">
                  {tab === 'trash'
                    ? 'Thùng rác MCC trống.'
                    : 'Chưa có nhân viên nào. Bạn có thể Thêm mới, Import CSV hoặc Đồng bộ kéo từ MCC.'}
                </td>
              </tr>
            ) : (
              sortedEmployees.map((emp, idx) => (
                <tr
                  key={emp.id}
                  className="border-b border-slate-100 dark:border-slate-800/70 hover:bg-slate-50/70 dark:hover:bg-slate-800/30"
                >
                  <td className="p-3">
                    <input
                      type="checkbox"
                      checked={selectedIds.includes(emp.id)}
                      onChange={() => toggleSelect(emp.id)}
                    />
                  </td>
                  <td className="p-3 text-center font-mono text-slate-400">{(page - 1) * limit + idx + 1}</td>
                  <td className="p-3 font-mono font-bold text-accent">#{emp.enroll_id}</td>
                  <td className="p-3">
                    <button
                      onClick={() => openDrawer(emp)}
                      className="text-left font-semibold text-slate-900 dark:text-slate-100 hover:text-accent"
                    >
                      {emp.full_name}
                    </button>
                    <div className="flex flex-wrap items-center gap-1.5 mt-0.5">
                      <span className="text-[11px] font-mono text-slate-500">{emp.employee_code}</span>
                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300">
                        MCC: {emp.mcc_name || emp.full_name}
                      </span>
                    </div>
                  </td>
                  <td className="p-3">
                    <div>{emp.department_name || '—'}</div>
                    <div className="text-[11px] text-slate-400">{emp.position || '—'}</div>
                    <div className="mt-0.5">
                      {emp.default_shift_id ? (
                        <span className="inline-flex items-center gap-1 text-[10px] px-1.5 py-0.5 rounded bg-indigo-50 dark:bg-indigo-950/50 text-indigo-700 dark:text-indigo-300">
                          <Clock className="h-2.5 w-2.5" />
                          {shifts.find((s) => s.id === emp.default_shift_id)?.name || 'Đã gán ca'}
                        </span>
                      ) : (
                        <span className="text-[10px] text-slate-400 italic">Chưa gán ca</span>
                      )}
                    </div>
                  </td>
                  <td className="p-3">
                    {emp.privilege === 'admin' ? (
                      <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-amber-100 text-amber-800 dark:bg-amber-950/60 dark:text-amber-300 text-[11px] font-semibold">
                        <Shield className="h-3 w-3" /> Admin
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300 text-[11px] font-medium">
                        User
                      </span>
                    )}
                  </td>
                  <td className="p-3 text-[11px]">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="inline-flex items-center gap-1">
                        <Fingerprint className="h-3.5 w-3.5 text-accent" />
                        {emp.fingerprint_count} VT
                      </span>
                      {emp.has_face && (
                        <span className="px-1.5 py-0.5 rounded bg-emerald-100 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300 text-[10px] font-medium">
                          Khuôn mặt
                        </span>
                      )}
                      {emp.card_number && <span className="font-mono text-slate-500">Thẻ: {emp.card_number}</span>}
                    </div>
                    {canManageMccPassword && (
                      <div className="flex items-center gap-1.5 mt-1 text-[11px] text-slate-500">
                        <KeyRound className="h-3 w-3 text-slate-400" />
                        <span>MK:</span>
                        {emp.mcc_password ? (
                          <>
                            <span className="font-mono text-slate-700 dark:text-slate-200">
                              {revealedPwIds[emp.id] ? emp.mcc_password : '••••••'}
                            </span>
                            <button
                              type="button"
                              onClick={() =>
                                setRevealedPwIds((prev) => ({ ...prev, [emp.id]: !prev[emp.id] }))
                              }
                              className="p-0.5 rounded hover:bg-slate-200 dark:hover:bg-slate-700 text-slate-400 hover:text-slate-700 dark:hover:text-slate-200"
                              title={revealedPwIds[emp.id] ? 'Ẩn mật khẩu' : 'Hiện mật khẩu'}
                            >
                              {revealedPwIds[emp.id] ? (
                                <EyeOff className="h-3 w-3" />
                              ) : (
                                <Eye className="h-3 w-3" />
                              )}
                            </button>
                          </>
                        ) : (
                          <span className="italic text-slate-400">Chưa đặt</span>
                        )}
                      </div>
                    )}
                  </td>
                  <td className="p-3">
                    <span className="px-2 py-0.5 rounded-full bg-slate-100 dark:bg-slate-800 text-[11px] font-medium">
                      {STATUS_LABELS[emp.status] || emp.status}
                    </span>
                    {emp.mcc_deleted_at && (
                      <div className="text-[10px] text-rose-500 mt-0.5">Đã xóa trên MCC</div>
                    )}
                  </td>
                  <td className="p-3 text-right">
                    <button
                      onClick={() => openDrawer(emp)}
                      className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg border border-slate-300 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800 text-[11px] font-medium"
                      title="Chỉnh sửa hồ sơ nhân viên"
                    >
                      <Pencil className="h-3 w-3" /> Sửa
                    </button>
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>

      {/* Thanh phân trang */}
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-slate-500">
        <div>
          Tổng <strong className="text-slate-900 dark:text-slate-100">{total}</strong> nhân viên · Trang{' '}
          <strong>{page}</strong> / {Math.max(1, Math.ceil(total / limit))}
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
            disabled={page >= Math.max(1, Math.ceil(total / limit))}
            onClick={() => setPage((p) => p + 1)}
            className="px-2.5 py-1 rounded border border-slate-300 dark:border-slate-700 disabled:opacity-40"
          >
            Trang sau
          </button>
        </div>
      </div>

      {/* Modal Thêm Nhân viên */}
      {createOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleCreate}
            className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3 shadow-xl text-xs"
          >
            <h3 className="text-base font-bold">Thêm Nhân viên mới</h3>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-medium mb-1">Mã nhân viên *</label>
                <input
                  value={fCode}
                  onChange={(e) => setFCode(e.target.value)}
                  placeholder="VD: NV001"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Enroll ID (trên MCC) *</label>
                <input
                  type="number"
                  value={fEnroll}
                  onChange={(e) => setFEnroll(e.target.value)}
                  placeholder="VD: 101"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-medium mb-1">Họ và tên (Hồ sơ) *</label>
                <input
                  value={fName}
                  onChange={(e) => setFName(e.target.value)}
                  placeholder="Nguyễn Văn A"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Tên trên MCC</label>
                <input
                  value={fMccName}
                  onChange={(e) => setFMccName(e.target.value)}
                  placeholder="NGUYEN VAN A"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
            </div>
            {canManageMccPassword && (
              <div>
                <label className="block font-medium mb-1">Mật khẩu MCC (tối đa 8 ký tự)</label>
                <input
                  value={fMccPassword}
                  onChange={(e) => setFMccPassword(e.target.value)}
                  maxLength={8}
                  placeholder="Để trống nếu không đặt mật khẩu trên MCC"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
            )}
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-medium mb-1">Phòng ban</label>
                <select
                  value={fDept}
                  onChange={(e) => setFDept(e.target.value)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  <option value="">-- Chưa gán --</option>
                  {departments.map((d) => (
                    <option key={d.id} value={d.id}>{d.name}</option>
                  ))}
                </select>
              </div>
              <div>
                <label className="block font-medium mb-1">Chức vụ</label>
                <input
                  value={fPos}
                  onChange={(e) => setFPos(e.target.value)}
                  placeholder="Nhân viên"
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-medium mb-1">Số điện thoại</label>
                <input
                  value={fPhone}
                  onChange={(e) => setFPhone(e.target.value)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                />
              </div>
              <div>
                <label className="block font-medium mb-1">Mã thẻ từ</label>
                <input
                  value={fCard}
                  onChange={(e) => setFCard(e.target.value)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                />
              </div>
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <button type="button" onClick={() => setCreateOpen(false)} className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700">
                Đóng
              </button>
              <button type="submit" className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold">
                Lưu nhân viên
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Modal Chi tiết & Sửa Nhân viên 4 Tab */}
      {detail && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
          onClick={() => setDetail(null)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-2xl max-h-[90vh] bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 flex flex-col text-xs shadow-2xl"
          >
            <div className="flex items-center justify-between pb-3 border-b border-slate-200 dark:border-slate-800">
              <div className="flex items-center gap-2 font-bold text-base">
                <UserCheck className="h-4 w-4 text-accent" />
                <span>{detail.employee.full_name}</span>
                <span className="text-xs font-mono text-slate-400">
                  ({detail.employee.employee_code} · #{detail.employee.enroll_id})
                </span>
              </div>
              <button onClick={() => setDetail(null)} className="p-1 text-slate-400 hover:text-slate-600">
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="grid grid-cols-4 border-b border-slate-200 dark:border-slate-800 font-semibold text-[11px] mt-2 shrink-0">
              {[
                { k: 'basic', l: 'Cơ bản' },
                { k: 'attendance', l: 'Chấm công' },
                { k: 'bio', l: 'Sinh trắc' },
                { k: 'history', l: 'Lịch sử' },
              ].map((t) => (
                <button
                  key={t.k}
                  type="button"
                  onClick={() => setDrawerTab(t.k as any)}
                  className={`py-2 border-b-2 ${
                    drawerTab === t.k ? 'border-accent text-accent' : 'border-transparent text-slate-500'
                  }`}
                >
                  {t.l}
                </button>
              ))}
            </div>

            <form onSubmit={handleUpdateDrawer} className="flex-1 flex flex-col min-h-0">
              <div className="flex-1 overflow-y-auto thin-scroll py-4 space-y-3 pr-1">
              {drawerTab === 'basic' && (
                <>
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                    <div>
                      <label className="block font-medium mb-1">Mã nhân viên *</label>
                      <input
                        value={editCode}
                        onChange={(e) => setEditCode(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                      />
                    </div>
                    <div>
                      <label className="block font-medium mb-1">Enroll ID (trên MCC) *</label>
                      <input
                        type="number"
                        min={1}
                        value={editEnroll}
                        onChange={(e) => setEditEnroll(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                      />
                    </div>
                    <div>
                      <label className="block font-medium mb-1">Họ và tên *</label>
                      <input
                        value={editName}
                        onChange={(e) => setEditName(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                      />
                    </div>
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                    <div>
                      <label className="block font-medium mb-1">Tên hiển thị trên MCC</label>
                      <input
                        value={editMccName}
                        onChange={(e) => setEditMccName(e.target.value)}
                        placeholder="VD: NGUYEN VAN A (để trống nếu dùng theo Họ tên)"
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                      />
                      <p className="text-[11px] text-slate-400 mt-1">
                        Khi đồng bộ xuống máy chấm công, hệ thống chỉ gửi tên này lên MCC.
                      </p>
                    </div>
                    {canManageMccPassword && (
                      <div>
                        <label className="block font-medium mb-1">Mật khẩu trên MCC (tối đa 8 ký tự)</label>
                        <input
                          value={editMccPassword}
                          onChange={(e) => setEditMccPassword(e.target.value)}
                          maxLength={8}
                          placeholder="Chưa có mật khẩu trên MCC"
                          className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                        />
                      </div>
                    )}
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                    <div>
                      <label className="block font-medium mb-1">Phòng ban</label>
                      <select
                        value={editDept}
                        onChange={(e) => setEditDept(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                      >
                        <option value="">-- Chưa gán --</option>
                        {departments.map((d) => (
                          <option key={d.id} value={d.id}>{d.name}</option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label className="block font-medium mb-1">Chức vụ</label>
                      <input
                        value={editPos}
                        onChange={(e) => setEditPos(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                      />
                    </div>
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3">
                    <div>
                      <label className="block font-medium mb-1">Trạng thái làm việc</label>
                      <select
                        value={editStatus}
                        onChange={(e) => setEditStatus(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                      >
                        <option value="active">Đang làm việc</option>
                        <option value="probation">Thử việc</option>
                        <option value="maternity">Nghỉ thai sản</option>
                        <option value="resigned">Đã nghỉ việc</option>
                      </select>
                    </div>
                    <div>
                      <label className="block font-medium mb-1">Ngày vào làm</label>
                      <input
                        type="date"
                        value={editJoinedAt}
                        onChange={(e) => setEditJoinedAt(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                      />
                    </div>
                    <div>
                      <label className="block font-medium mb-1">SĐT</label>
                      <input
                        value={editPhone}
                        onChange={(e) => setEditPhone(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                      />
                    </div>
                    <div>
                      <label className="block font-medium mb-1">Email cá nhân</label>
                      <input
                        type="email"
                        value={editEmail}
                        onChange={(e) => setEditEmail(e.target.value)}
                        placeholder="email@company.com"
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
                      />
                    </div>
                  </div>
                </>
              )}

              {drawerTab === 'attendance' && (
                <>
                  <div className="p-3 rounded-lg bg-slate-50 dark:bg-slate-800/60">
                    <div className="text-[11px] text-slate-500">Mã chấm công (Enroll ID trên MCC)</div>
                    <div className="font-mono font-bold text-sm text-accent">#{editEnroll || detail.employee.enroll_id}</div>
                  </div>
                  <div>
                    <label className="block font-medium mb-1">Ca làm việc mặc định</label>
                    <select
                      value={editShift}
                      onChange={(e) => setEditShift(e.target.value)}
                      className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                    >
                      <option value="">-- Mặc định hệ thống (08:00–17:00) --</option>
                      {shifts.map((s) => (
                        <option key={s.id} value={s.id}>{s.name} ({s.start_time}–{s.end_time})</option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label className="block font-medium mb-1">Quỹ phép năm còn lại (ngày)</label>
                    <input
                      type="number"
                      step="0.5"
                      value={editLeave}
                      onChange={(e) => setEditLeave(e.target.value)}
                      className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                    />
                  </div>
                </>
              )}

              {drawerTab === 'bio' && (
                <>
                  <div>
                    <label className="block font-medium mb-1">Mã thẻ từ (Card Number)</label>
                    <input
                      value={editCard}
                      onChange={(e) => setEditCard(e.target.value)}
                      className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                    />
                  </div>
                  <div className="grid grid-cols-2 gap-3">
                    <div>
                      <label className="block font-medium mb-1">Số lượng vân tay</label>
                      <input
                        type="number"
                        min={0}
                        max={10}
                        value={editFpCount}
                        onChange={(e) => setEditFpCount(e.target.value)}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
                      />
                    </div>
                    <div>
                      <label className="block font-medium mb-1">Quyền trên MCC</label>
                      <select
                        value={editPrivilege}
                        onChange={(e) => setEditPrivilege(e.target.value as 'user' | 'admin')}
                        className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                      >
                        <option value="user">Nhân viên (User)</option>
                        <option value="admin">Quản trị viên (Admin)</option>
                      </select>
                    </div>
                  </div>
                  <label className="flex items-center gap-2 p-2.5 rounded-lg border border-slate-200 dark:border-slate-800 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={editHasFace}
                      onChange={(e) => setEditHasFace(e.target.checked)}
                    />
                    <span>Đã đăng ký khuôn mặt (Face ID)</span>
                  </label>
                  <p className="text-[11px] text-slate-400">
                    Lưu ý: Thông số vân tay / khuôn mặt chỉnh tại đây cập nhật hồ sơ quản lý trên phần mềm; mẫu sinh trắc học phần cứng cần đăng ký trực tiếp trên MCC hoặc đồng bộ kéo từ MCC.
                  </p>
                </>
              )}

              {drawerTab === 'history' && (
                <div className="space-y-2">
                  {detail.history.length === 0 ? (
                    <div className="text-center text-slate-400 py-6">Chưa có lịch sử điều chuyển</div>
                  ) : (
                    detail.history.map((h) => (
                      <div key={h.id} className="p-2.5 rounded-lg border border-slate-200 dark:border-slate-800">
                        <div className="font-semibold">{h.change_type}</div>
                        <div className="text-[11px] text-slate-500">
                          {h.old_value || '—'} → {h.new_value || '—'}
                        </div>
                        <div className="text-[10px] text-slate-400">{formatDateTimeVN(h.created_at)}</div>
                      </div>
                    ))
                  )}
                </div>
              )}

              </div>

              <div className="pt-3 border-t border-slate-200 dark:border-slate-800 space-y-2 shrink-0">
                {devices.length > 0 && (
                  <div className="flex items-center gap-2">
                    <select
                      value={pushDeviceId}
                      onChange={(e) => setPushDeviceId(e.target.value)}
                      className="flex-1 px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900 text-xs"
                    >
                      {devices.map((d) => (
                        <option key={d.id} value={d.id}>{d.name} ({d.ip_address})</option>
                      ))}
                    </select>
                    <button
                      type="button"
                      onClick={() => saveEmployeeDrawer(true)}
                      className="px-3 py-1.5 rounded-lg bg-emerald-600 text-white font-semibold hover:opacity-95"
                    >
                      Lưu & Đẩy xuống MCC
                    </button>
                  </div>
                )}
                <div className="flex justify-end gap-2">
                  <button
                    type="button"
                    onClick={() => setDetail(null)}
                    className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
                  >
                    Đóng
                  </button>
                  <button type="submit" className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold">
                    Lưu thay đổi
                  </button>
                </div>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Modal Đồng bộ 2 chiều MCC */}
      {syncOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleSyncDevices}
            className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3.5 shadow-xl text-xs"
          >
            <h3 className="text-base font-bold">Đồng bộ Nhân viên 2 chiều với MCC</h3>
            <div>
              <label className="block font-medium mb-1">Chọn Máy chấm công</label>
              <select
                value={syncDeviceId}
                onChange={(e) => setSyncDeviceId(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                {devices.map((d) => (
                  <option key={d.id} value={d.id}>{d.name} ({d.ip_address}:{d.port})</option>
                ))}
              </select>
            </div>
            <div>
              <label className="block font-medium mb-1">Chiều đồng bộ</label>
              <div className="flex gap-4">
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input type="radio" checked={syncDirection === 'pull'} onChange={() => setSyncDirection('pull')} />
                  <span>Kéo từ MCC về phần mềm</span>
                </label>
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input type="radio" checked={syncDirection === 'push'} onChange={() => setSyncDirection('push')} />
                  <span>Đẩy từ phần mềm lên MCC</span>
                </label>
              </div>
            </div>
            {syncDirection === 'pull' && (
              <div>
                <label className="block font-medium mb-1">Xử lý trùng Enroll ID</label>
                <div className="flex gap-4">
                  <label className="inline-flex items-center gap-1.5 cursor-pointer">
                    <input type="radio" checked={syncConflict === 'skip'} onChange={() => setSyncConflict('skip')} />
                    <span>Bỏ qua nếu đã có</span>
                  </label>
                  <label className="inline-flex items-center gap-1.5 cursor-pointer">
                    <input type="radio" checked={syncConflict === 'overwrite'} onChange={() => setSyncConflict('overwrite')} />
                    <span>Ghi đè thông tin</span>
                  </label>
                </div>
              </div>
            )}
            <div className="flex justify-end gap-2 pt-1">
              <button type="button" onClick={() => setSyncOpen(false)} className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700">
                Đóng
              </button>
              <button type="submit" disabled={syncing} className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold disabled:opacity-50">
                {syncing ? 'Đang đồng bộ...' : 'Thực hiện đồng bộ'}
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Modal Xóa hẳn trên MCC */}
      {purgeOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <div className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3.5 shadow-xl text-xs">
            <h3 className="text-base font-bold text-rose-600">Xóa hẳn User trên Máy chấm công</h3>
            <p className="text-slate-600 dark:text-slate-300">
              Chọn các máy chấm công sẽ xóa vĩnh viễn {selectedIds.length} nhân viên đã chọn:
            </p>
            <div className="space-y-1.5 max-h-40 overflow-y-auto">
              {devices.map((d) => (
                <label key={d.id} className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={purgeDeviceIds.includes(d.id)}
                    onChange={(e) =>
                      setPurgeDeviceIds((prev) =>
                        e.target.checked ? [...prev, d.id] : prev.filter((x) => x !== d.id)
                      )
                    }
                  />
                  <span>{d.name} ({d.ip_address})</span>
                </label>
              ))}
            </div>
            <div className="flex justify-end gap-2 pt-1">
              <button onClick={() => setPurgeOpen(false)} className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700">
                Hủy
              </button>
              <button onClick={handlePurgeMcc} className="px-4 py-1.5 rounded-lg bg-rose-600 text-white font-semibold">
                Xác nhận xóa trên MCC
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Modal Phân ca nâng cao cho nhân viên đang chọn */}
      {advShiftOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <div className="w-full max-w-lg bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3 shadow-xl text-xs">
            <div className="flex items-center justify-between">
              <h3 className="text-base font-bold flex items-center gap-2">
                <Clock className="h-4 w-4 text-accent" /> Phân ca nâng cao ({selectedIds.length} NV đã chọn)
              </h3>
              <button onClick={() => setAdvShiftOpen(false)} className="text-slate-400 hover:text-slate-600">
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-medium mb-1">Ca làm việc *</label>
                <select
                  value={advShiftId}
                  onChange={(e) => setAdvShiftId(e.target.value)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  {shifts.map((s) => (
                    <option key={s.id} value={s.id}>{s.name} ({s.start_time}–{s.end_time})</option>
                  ))}
                </select>
              </div>
              <div>
                <label className="block font-medium mb-1">Kiểu phân ca</label>
                <select
                  value={advType}
                  onChange={(e) => setAdvType(e.target.value as 'weekday' | 'date_range')}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  <option value="weekday">Theo Thứ trong tuần (T2–CN)</option>
                  <option value="date_range">Theo Khoảng ngày</option>
                </select>
              </div>
            </div>
            {advType === 'weekday' && (
              <div className="space-y-1.5">
                <div className="flex flex-wrap items-center gap-1.5">
                  {[
                    { num: 1, label: 'T2' },
                    { num: 2, label: 'T3' },
                    { num: 3, label: 'T4' },
                    { num: 4, label: 'T5' },
                    { num: 5, label: 'T6' },
                    { num: 6, label: 'T7' },
                    { num: 7, label: 'CN' },
                  ].map((w) => (
                    <button
                      key={w.num}
                      type="button"
                      onClick={() =>
                        setAdvWeekdays((prev) =>
                          prev.includes(w.num) ? prev.filter((x) => x !== w.num) : [...prev, w.num].sort()
                        )
                      }
                      className={`px-2.5 py-1 rounded border font-semibold ${
                        advWeekdays.includes(w.num)
                          ? 'bg-accent text-white border-accent'
                          : 'border-slate-300 dark:border-slate-700'
                      }`}
                    >
                      {w.label}
                    </button>
                  ))}
                  <button type="button" onClick={() => setAdvWeekdays([1, 2, 3, 4, 5])} className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 text-[11px]">T2–T6</button>
                  <button type="button" onClick={() => setAdvWeekdays([6, 7])} className="px-2 py-1 rounded border border-slate-300 dark:border-slate-700 text-[11px]">T7+CN</button>
                </div>
              </div>
            )}
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="block font-medium mb-1">
                  {advType === 'date_range' ? 'Từ ngày *' : 'Hiệu lực từ ngày (tùy chọn)'}
                </label>
                <input type="date" value={advDateFrom} onChange={(e) => setAdvDateFrom(e.target.value)} className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
              </div>
              <div>
                <label className="block font-medium mb-1">
                  {advType === 'date_range' ? 'Đến ngày *' : 'Hiệu lực đến ngày (tùy chọn)'}
                </label>
                <input type="date" value={advDateTo} onChange={(e) => setAdvDateTo(e.target.value)} className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono" />
              </div>
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <button onClick={() => setAdvShiftOpen(false)} className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700">Hủy</button>
              <button
                disabled={advSaving}
                onClick={async () => {
                  setAdvSaving(true);
                  try {
                    const res = await apiFetch<{ created: number }>('/shift-schedules/bulk', {
                      method: 'POST',
                      body: JSON.stringify({
                        employee_ids: selectedIds,
                        shift_id: advShiftId,
                        schedule_type: advType,
                        date_from: advDateFrom || null,
                        date_to: advDateTo || null,
                        weekdays: advType === 'weekday' ? advWeekdays : null,
                      }),
                    });
                    pushToast(`Đã phân ca nâng cao cho ${res.created} nhân viên`, 'success');
                    setAdvShiftOpen(false);
                  } catch (err) {
                    pushToast('Phân ca nâng cao thất bại', 'error', err instanceof Error ? err.message : String(err));
                  } finally {
                    setAdvSaving(false);
                  }
                }}
                className="px-4 py-1.5 rounded-lg bg-accent text-white font-semibold disabled:opacity-50"
              >
                {advSaving ? 'Đang lưu...' : 'Áp dụng lịch ca'}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Modal Gán ca nhanh hàng loạt */}
      {quickShiftOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleQuickAssignShift}
            className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3.5 shadow-xl text-xs"
          >
            <div className="flex items-center justify-between">
              <h3 className="text-base font-bold flex items-center gap-1.5">
                <Clock className="h-4 w-4 text-accent" /> Gán ca nhanh hàng loạt
              </h3>
              <button type="button" onClick={() => setQuickShiftOpen(false)} className="text-slate-400 hover:text-slate-600">
                <X className="h-4 w-4" />
              </button>
            </div>
            <div>
              <label className="block font-medium mb-1">Phạm vi áp dụng</label>
              <select
                value={quickShiftScope}
                onChange={(e) => setQuickShiftScope(e.target.value as 'selected' | 'unassigned' | 'department' | 'all')}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="unassigned">Toàn bộ nhân viên chưa có ca mặc định</option>
                <option value="selected" disabled={selectedIds.length === 0}>
                  Nhân viên đang tick chọn ({selectedIds.length} người)
                </option>
                <option value="department">Theo phòng ban</option>
                <option value="all">Tất cả nhân viên đang làm việc</option>
              </select>
            </div>
            {quickShiftScope === 'department' && (
              <div>
                <label className="block font-medium mb-1">Chọn phòng ban</label>
                <select
                  value={quickShiftDeptId}
                  onChange={(e) => setQuickShiftDeptId(e.target.value)}
                  className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
                >
                  <option value="">-- Chọn phòng ban --</option>
                  {departments.map((d) => (
                    <option key={d.id} value={d.id}>{d.name}</option>
                  ))}
                </select>
              </div>
            )}
            <div>
              <label className="block font-medium mb-1">Ca làm việc mặc định</label>
              <select
                value={quickShiftId}
                onChange={(e) => setQuickShiftId(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-white dark:bg-slate-900"
              >
                <option value="">-- Bỏ gán ca mặc định --</option>
                {shifts.map((s) => (
                  <option key={s.id} value={s.id}>{s.name}</option>
                ))}
              </select>
            </div>
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setQuickShiftOpen(false)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={quickShiftSaving}
                className="px-4 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white font-semibold disabled:opacity-50"
              >
                {quickShiftSaving ? 'Đang áp dụng...' : 'Áp dụng gán ca'}
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
};
