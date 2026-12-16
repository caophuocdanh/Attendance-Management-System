import React, { useCallback, useEffect, useState } from 'react';
import { AlertTriangle, Building2, Edit2, Plus, RefreshCw, Trash2 } from 'lucide-react';
import { apiFetch } from '../../lib/api';
import { useToast } from '../../app/ToastProvider';
import { useTableSort } from '../../lib/useTableSort';
import { SortableTh } from '../../components/SortableTh';

export interface DepartmentItem {
  id: string;
  code: string;
  name: string;
  description?: string | null;
  employee_count: number;
  created_at: string;
}

export const DepartmentsPage: React.FC = () => {
  const { pushToast } = useToast();
  const [departments, setDepartments] = useState<DepartmentItem[]>([]);
  const [loading, setLoading] = useState(true);

  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<DepartmentItem | null>(null);
  const [code, setCode] = useState('');
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');

  const {
    sortedRows: sortedDepartments,
    sortState,
    toggleSort,
  } = useTableSort(departments, {
    code: (d) => d.code,
    name: (d) => d.name,
    description: (d) => d.description || '',
    employee_count: (d) => d.employee_count,
  });

  const [confirmDelete, setConfirmDelete] = useState<DepartmentItem | null>(null);

  const loadDepartments = useCallback(async () => {
    try {
      const data = await apiFetch<DepartmentItem[]>('/departments');
      setDepartments(data);
    } catch (err) {
      pushToast('Không tải được phòng ban', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [pushToast]);

  useEffect(() => {
    loadDepartments();
  }, [loadDepartments]);

  const openCreate = () => {
    setEditing(null);
    setCode('');
    setName('');
    setDescription('');
    setModalOpen(true);
  };

  const openEdit = (d: DepartmentItem) => {
    setEditing(d);
    setCode(d.code);
    setName(d.name);
    setDescription(d.description || '');
    setModalOpen(true);
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!code.trim() || !name.trim()) {
      pushToast('Vui lòng nhập Mã và Tên phòng ban', 'warning');
      return;
    }
    try {
      if (editing) {
        await apiFetch(`/departments/${editing.id}`, {
          method: 'PUT',
          body: JSON.stringify({
            code: code.trim(),
            name: name.trim(),
            description: description.trim() || null,
          }),
        });
        pushToast('Đã cập nhật phòng ban', 'success');
      } else {
        await apiFetch('/departments', {
          method: 'POST',
          body: JSON.stringify({
            code: code.trim(),
            name: name.trim(),
            description: description.trim() || null,
          }),
        });
        pushToast('Đã thêm phòng ban mới', 'success');
      }
      setModalOpen(false);
      await loadDepartments();
    } catch (err) {
      pushToast('Lưu phòng ban thất bại', 'error', err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold">Quản lý Phòng ban</h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Cấu trúc phòng ban phẳng phục vụ phân nhóm nhân viên và báo cáo chấm công
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={loadDepartments}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700 text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <RefreshCw className="h-3.5 w-3.5" /> Làm mới
          </button>
          <button
            onClick={openCreate}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white text-xs font-semibold"
          >
            <Plus className="h-3.5 w-3.5" /> Thêm Phòng ban
          </button>
        </div>
      </div>

      <div className="bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 overflow-x-auto">
        <table className="w-full text-left border-collapse text-xs">
          <thead>
            <tr className="border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-800/50 text-slate-500">
              <th className="p-3 w-12 text-center">STT</th>
              <SortableTh label="Mã PB" sortKey="code" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Tên phòng ban" sortKey="name" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Mô tả" sortKey="description" sortState={sortState} onSort={toggleSort} />
              <SortableTh label="Số nhân viên" sortKey="employee_count" sortState={sortState} onSort={toggleSort} />
              <th className="p-3 text-right">Thao tác</th>
            </tr>
          </thead>
          <tbody>
            {loading ? (
              <tr>
                <td colSpan={6} className="p-6 text-center text-slate-400">
                  Đang tải...
                </td>
              </tr>
            ) : departments.length === 0 ? (
              <tr>
                <td colSpan={6} className="p-6 text-center text-slate-400">
                  Chưa có phòng ban nào. Bấm "Thêm Phòng ban" để tạo mới.
                </td>
              </tr>
            ) : (
              sortedDepartments.map((d, idx) => (
                <tr
                  key={d.id}
                  className="border-b border-slate-100 dark:border-slate-800/70 hover:bg-slate-50/70 dark:hover:bg-slate-800/30"
                >
                  <td className="p-3 text-center font-mono text-slate-400">{idx + 1}</td>
                  <td className="p-3 font-mono font-semibold">{d.code}</td>
                  <td className="p-3 font-semibold text-slate-900 dark:text-slate-100 flex items-center gap-2">
                    <Building2 className="h-3.5 w-3.5 text-accent" />
                    {d.name}
                  </td>
                  <td className="p-3 text-slate-500">{d.description || '—'}</td>
                  <td className="p-3 font-mono font-bold text-accent">{d.employee_count}</td>
                  <td className="p-3">
                    <div className="flex items-center justify-end gap-1.5">
                      <button
                        onClick={() => openEdit(d)}
                        title="Sửa phòng ban"
                        className="h-7 w-7 inline-flex items-center justify-center rounded-lg border border-slate-200 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-800"
                      >
                        <Edit2 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        onClick={() => setConfirmDelete(d)}
                        title="Xóa phòng ban"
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

      {modalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleSave}
            className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-3 shadow-xl text-xs"
          >
            <h3 className="text-base font-bold">
              {editing ? 'Cập nhật Phòng ban' : 'Thêm Phòng ban mới'}
            </h3>
            <div>
              <label className="block font-medium mb-1">Mã phòng ban *</label>
              <input
                value={code}
                onChange={(e) => setCode(e.target.value)}
                placeholder="VD: PB-IT"
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent font-mono"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Tên phòng ban *</label>
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="VD: Phòng Kỹ thuật"
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Mô tả</label>
              <input
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="Ghi chú..."
                className="w-full px-2.5 py-1.5 rounded border border-slate-300 dark:border-slate-700 bg-transparent"
              />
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
                Lưu phòng ban
              </button>
            </div>
          </form>
        </div>
      )}

      {confirmDelete && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <div className="w-full max-w-md bg-white dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-800 p-5 space-y-4 shadow-xl text-xs">
            <div className="flex items-center gap-2 text-amber-600 font-bold text-sm">
              <AlertTriangle className="h-5 w-5" />
              <span>Xóa phòng ban "{confirmDelete.name}"?</span>
            </div>
            <p className="text-slate-600 dark:text-slate-300">
              Nhân viên thuộc phòng ban này sẽ được chuyển về trạng thái chưa gán phòng ban.
            </p>
            <div className="flex justify-end gap-2">
              <button
                onClick={() => setConfirmDelete(null)}
                className="px-3 py-1.5 rounded-lg border border-slate-300 dark:border-slate-700"
              >
                Hủy
              </button>
              <button
                onClick={async () => {
                  try {
                    await apiFetch(`/departments/${confirmDelete.id}`, { method: 'DELETE' });
                    pushToast('Đã xóa phòng ban', 'success');
                    await loadDepartments();
                  } catch (err) {
                    pushToast('Xóa thất bại', 'error', err instanceof Error ? err.message : String(err));
                  } finally {
                    setConfirmDelete(null);
                  }
                }}
                className="px-3 py-1.5 rounded-lg bg-rose-600 text-white font-semibold"
              >
                Xác nhận xóa
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
