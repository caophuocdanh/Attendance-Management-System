import React, { useEffect, useRef, useState } from 'react';
import {
  Activity,
  Bell,
  Building2,
  CalendarClock,
  ChevronLeft,
  ChevronRight,
  Cpu,
  DatabaseBackup,
  Download,
  FileSpreadsheet,
  LayoutDashboard,
  LogOut,
  Menu,
  Moon,
  Palette,
  RefreshCw,
  Search,
  Settings,
  Sun,
  Users,
  X,
} from 'lucide-react';
import { THEME_COLORS, useTheme } from '../app/ThemeProvider';
import { useSse } from '../app/SseProvider';
import { apiFetch, UserProfile } from '../lib/api';
import { formatDateTimeVN } from '../lib/dateTime';

export type NavKey =
  | 'dashboard'
  | 'employees'
  | 'departments'
  | 'attendance'
  | 'devices'
  | 'reports'
  | 'backups'
  | 'settings';

interface ThreeColumnLayoutProps {
  user: UserProfile;
  companyName: string;
  activeNav: NavKey;
  onSelectNav: (nav: NavKey) => void;
  onLogout: () => void;
  onQuickPullEmployees?: () => void;
  onQuickPullLogs?: () => void;
  quickPullingEmployees?: boolean;
  quickPullingLogs?: boolean;
  children: React.ReactNode;
}

const MENU_ITEMS: { key: NavKey; label: string; icon: React.ReactNode; group: string }[] = [
  { key: 'dashboard', label: 'Tổng quan', icon: <LayoutDashboard className="h-4 w-4" />, group: 'Chính' },
  { key: 'departments', label: 'Phòng ban', icon: <Building2 className="h-4 w-4" />, group: 'Nhân sự' },
  { key: 'employees', label: 'Nhân viên', icon: <Users className="h-4 w-4" />, group: 'Nhân sự' },
  { key: 'attendance', label: 'Chấm công & Ca', icon: <CalendarClock className="h-4 w-4" />, group: 'Chấm công' },
  { key: 'devices', label: 'Máy chấm công', icon: <Cpu className="h-4 w-4" />, group: 'Thiết bị' },
  { key: 'reports', label: 'Báo cáo', icon: <FileSpreadsheet className="h-4 w-4" />, group: 'Báo cáo' },
  { key: 'backups', label: 'Sao lưu & Tự động', icon: <DatabaseBackup className="h-4 w-4" />, group: 'Hệ thống' },
  { key: 'settings', label: 'Cài đặt & Log', icon: <Settings className="h-4 w-4" />, group: 'Hệ thống' },
];

const DEFAULT_LEFT_PCT = 15;
const DEFAULT_RIGHT_PCT = 20;

export const ThreeColumnLayout: React.FC<ThreeColumnLayoutProps> = ({
  user,
  companyName,
  activeNav,
  onSelectNav,
  onLogout,
  onQuickPullEmployees,
  onQuickPullLogs,
  quickPullingEmployees,
  quickPullingLogs,
  children,
}) => {
  const { mode, color, toggleMode, setColor } = useTheme();
  const { connected, notifications, unreadCount, liveCheckins, syncJobs, errorLogs, markAllRead } = useSse();

  const containerRef = useRef<HTMLDivElement>(null);
  const [leftPct, setLeftPct] = useState<number>(() => {
    const saved = Number(localStorage.getItem('cc_layout_left_pct'));
    return saved >= 12 && saved <= 35 ? saved : DEFAULT_LEFT_PCT;
  });
  const [rightPct, setRightPct] = useState<number>(() => {
    const saved = Number(localStorage.getItem('cc_layout_right_pct'));
    return saved >= 14 && saved <= 35 ? saved : DEFAULT_RIGHT_PCT;
  });

  const [draggingSide, setDraggingSide] = useState<'left' | 'right' | null>(null);
  const [leftCollapsed, setLeftCollapsed] = useState(false);
  const [rightHidden, setRightHidden] = useState(false);
  const [mobileLeftOpen, setMobileLeftOpen] = useState(false);
  const [mobileRightOpen, setMobileRightOpen] = useState(false);
  const [rightTab, setRightTab] = useState<'notifications' | 'live' | 'errors'>('notifications');
  const [showColorPicker, setShowColorPicker] = useState(false);

  useEffect(() => {
    localStorage.setItem('cc_layout_left_pct', String(leftPct));
  }, [leftPct]);

  useEffect(() => {
    localStorage.setItem('cc_layout_right_pct', String(rightPct));
  }, [rightPct]);

  useEffect(() => {
    if (!draggingSide) return;
    const handleMouseMove = (e: MouseEvent) => {
      const container = containerRef.current;
      if (!container) return;
      const rect = container.getBoundingClientRect();
      if (rect.width <= 0) return;

      if (draggingSide === 'left') {
        const pct = ((e.clientX - rect.left) / rect.width) * 100;
        const clamped = Math.min(35, Math.max(12, Math.round(pct * 10) / 10));
        setLeftPct(clamped);
      } else {
        const pct = ((rect.right - e.clientX) / rect.width) * 100;
        const clamped = Math.min(35, Math.max(14, Math.round(pct * 10) / 10));
        setRightPct(clamped);
      }
    };

    const handleMouseUp = () => setDraggingSide(null);

    window.addEventListener('mousemove', handleMouseMove);
    window.addEventListener('mouseup', handleMouseUp);
    return () => {
      window.removeEventListener('mousemove', handleMouseMove);
      window.removeEventListener('mouseup', handleMouseUp);
    };
  }, [draggingSide]);

  const activeTitle = MENU_ITEMS.find((m) => m.key === activeNav)?.label || 'Tổng quan';
  const runningJobs = syncJobs.filter((j) => j.status === 'running');

  const LeftContent = (isCompact: boolean) => (
    <div className="flex flex-col h-full bg-white dark:bg-slate-900">
      {/* Logo & Tên công ty */}
      <div className="h-14 px-3 flex items-center gap-2.5 border-b border-slate-200 dark:border-slate-800 shrink-0">
        <div className="h-8 w-8 rounded-lg bg-accent text-white flex items-center justify-center font-bold shrink-0">
          CC
        </div>
        {!isCompact && (
          <div className="min-w-0">
            <div className="text-sm font-bold truncate">{companyName}</div>
            <div className="text-[11px] text-slate-500 dark:text-slate-400">Hệ thống Chấm công</div>
          </div>
        )}
      </div>

      {/* Menu điều hướng cuộn độc lập */}
      <nav className="flex-1 overflow-y-auto thin-scroll p-2 space-y-1">
        {MENU_ITEMS.map((item) => {
          const isActive = activeNav === item.key;
          return (
            <button
              key={item.key}
              onClick={() => {
                onSelectNav(item.key);
                setMobileLeftOpen(false);
              }}
              title={item.label}
              className={`w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-sm font-medium transition-colors ${
                isActive
                  ? 'bg-accent text-white shadow-sm'
                  : 'text-slate-700 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
              }`}
            >
              <span className="shrink-0">{item.icon}</span>
              {!isCompact && <span className="truncate">{item.label}</span>}
            </button>
          );
        })}
      </nav>

      {/* Footer Cột Trái: Tài khoản, Theme, Color Picker, Đăng xuất */}
      <div className="p-2.5 border-t border-slate-200 dark:border-slate-800 space-y-2 shrink-0">
        {showColorPicker && !isCompact && (
          <div className="p-2 rounded-lg bg-slate-100 dark:bg-slate-800 flex items-center justify-between gap-1">
            {THEME_COLORS.map((c) => (
              <button
                key={c.id}
                onClick={() => setColor(c.id)}
                title={c.label}
                aria-label={`Chọn màu ${c.label}`}
                className={`h-5 w-5 rounded-full border-2 transition-transform ${
                  color === c.id ? 'border-slate-900 dark:border-white scale-110' : 'border-transparent'
                }`}
                style={{ backgroundColor: c.hex }}
              />
            ))}
          </div>
        )}

        <div className={`flex items-center ${isCompact ? 'flex-col gap-1.5' : 'justify-between gap-1'}`}>
          <button
            onClick={toggleMode}
            title={mode === 'light' ? 'Chuyển Dark Mode' : 'Chuyển Light Mode'}
            aria-label="Đổi giao diện Sáng/Tối"
            className="p-1.5 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-600 dark:text-slate-300"
          >
            {mode === 'light' ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4" />}
          </button>
          {!isCompact && (
            <button
              onClick={() => setShowColorPicker((v) => !v)}
              title="Chọn màu chủ đạo"
              aria-label="Chọn màu chủ đạo"
              className="p-1.5 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800 text-accent"
            >
              <Palette className="h-4 w-4" />
            </button>
          )}
          <button
            onClick={onLogout}
            title="Đăng xuất"
            aria-label="Đăng xuất"
            className="p-1.5 rounded-md hover:bg-rose-50 dark:hover:bg-rose-950/40 text-rose-600"
          >
            <LogOut className="h-4 w-4" />
          </button>
        </div>

        {!isCompact && (
          <div className="px-2 py-1.5 rounded-md bg-slate-50 dark:bg-slate-800/70 flex items-center justify-between">
            <div className="min-w-0">
              <div className="text-xs font-semibold truncate">{user.full_name}</div>
              <div className="text-[10px] uppercase tracking-wide text-slate-500 dark:text-slate-400">
                {user.role}
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );

  const RightContent = (
    <div className="flex flex-col h-full bg-white dark:bg-slate-900">
      {/* Pinned Top: Progress Widget & Trạng thái Server */}
      <div className="p-3 border-b border-slate-200 dark:border-slate-800 space-y-2 shrink-0">
        <div className="flex items-center justify-between text-xs">
          <span className="font-semibold flex items-center gap-1.5 truncate">
            <Activity className={`h-3.5 w-3.5 shrink-0 ${connected ? 'text-emerald-500' : 'text-amber-500'}`} />
            <span className="truncate">{connected ? 'SSE: Đang kết nối' : 'SSE: Đang kết nối lại...'}</span>
          </span>
        </div>

        {runningJobs.map((job) => {
          const pct = job.total > 0 ? Math.round((job.current / job.total) * 100) : 0;
          return (
            <div key={job.job_id} className="p-2 rounded-lg bg-accent-soft border border-accent/20 text-xs space-y-1">
              <div className="flex justify-between items-center gap-1 font-medium">
                <span className="truncate">{job.job_type}: {job.device_name}</span>
                <div className="flex items-center gap-1.5 shrink-0">
                  <span>{job.total > 0 ? `${job.current}/${job.total}` : 'Đang kết nối...'}</span>
                  <button
                    onClick={() => apiFetch(`/jobs/${job.job_id}/cancel`, { method: 'POST' }).catch(() => {})}
                    className="px-1.5 py-0.5 rounded bg-rose-500 text-white text-[10px] hover:bg-rose-600"
                    title="Hủy tác vụ"
                  >
                    Hủy
                  </button>
                </div>
              </div>
              <div className="w-full h-1.5 bg-slate-200 dark:bg-slate-700 rounded-full overflow-hidden">
                <div className="h-full bg-accent transition-all" style={{ width: `${pct}%` }} />
              </div>
            </div>
          );
        })}
      </div>

      {/* 3 Tabs */}
      <div className="grid grid-cols-3 border-b border-slate-200 dark:border-slate-800 text-xs font-medium shrink-0">
        <button
          onClick={() => setRightTab('notifications')}
          className={`py-2.5 flex items-center justify-center gap-1 border-b-2 ${
            rightTab === 'notifications'
              ? 'border-accent text-accent'
              : 'border-transparent text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
          }`}
        >
          <span className="truncate">Thông báo</span>
          {unreadCount > 0 && (
            <span className="px-1.5 py-0.2 rounded-full bg-rose-500 text-white text-[10px]">{unreadCount}</span>
          )}
        </button>
        <button
          onClick={() => setRightTab('live')}
          className={`py-2.5 border-b-2 truncate ${
            rightTab === 'live'
              ? 'border-accent text-accent'
              : 'border-transparent text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
          }`}
        >
          Live & MCC
        </button>
        <button
          onClick={() => setRightTab('errors')}
          className={`py-2.5 border-b-2 truncate ${
            rightTab === 'errors'
              ? 'border-accent text-accent'
              : 'border-transparent text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
          }`}
        >
          Nhật ký
        </button>
      </div>

      {/* Nội dung Tab cuộn độc lập */}
      <div className="flex-1 overflow-y-auto thin-scroll p-3 space-y-2.5">
        {rightTab === 'notifications' && (
          <>
            {notifications.length > 0 && unreadCount > 0 && (
              <div className="flex justify-end">
                <button onClick={markAllRead} className="text-[11px] text-accent hover:underline">
                  Đánh dấu tất cả đã đọc
                </button>
              </div>
            )}
            {notifications.length === 0 ? (
              <div className="text-xs text-slate-400 text-center py-8">Chưa có thông báo nào</div>
            ) : (
              notifications.map((n) => (
                <div
                  key={n.id}
                  className={`p-2.5 rounded-lg border text-xs ${
                    n.is_read
                      ? 'border-slate-200 dark:border-slate-800 opacity-75'
                      : 'border-accent/30 bg-accent-soft'
                  }`}
                >
                  <div className="font-semibold text-slate-900 dark:text-slate-100">{n.title}</div>
                  <div className="text-slate-600 dark:text-slate-400 mt-0.5">{n.message}</div>
                  <div className="text-[10px] text-slate-400 mt-1">{formatDateTimeVN(n.created_at)}</div>
                </div>
              ))
            )}
          </>
        )}

        {rightTab === 'live' && (
          <div className="space-y-2">
            {liveCheckins.length === 0 ? (
              <div className="text-xs text-slate-400 text-center py-8">
                Đang chờ dữ liệu quẹt thẻ realtime từ MCC...
              </div>
            ) : (
              liveCheckins.map((c, idx) => (
                <div key={idx} className="p-2 rounded-lg border border-slate-200 dark:border-slate-800 text-xs">
                  <div className="font-semibold">{c.employee_name} (#{c.enroll_id})</div>
                  <div className="text-slate-500 text-[11px]">{c.device_name} • {c.punch_time}</div>
                </div>
              ))
            )}
          </div>
        )}

        {rightTab === 'errors' && (
          <div className="space-y-1.5 font-mono text-[11px]">
            {errorLogs.length === 0 ? (
              <div className="text-xs font-sans text-slate-400 text-center py-8">Chưa có nhật ký</div>
            ) : (
              errorLogs.map((log, idx) => {
                const isErr = log.category === 'device_error' || log.category === 'ddos';
                return (
                  <div key={idx} className="p-2 rounded bg-slate-100 dark:bg-slate-800/80 break-words">
                    <span className="text-slate-500">[{log.time}]</span>{' '}
                    <span
                      className={`font-semibold ${
                        isErr
                          ? 'text-rose-600 dark:text-rose-400'
                          : 'text-emerald-600 dark:text-emerald-400'
                      }`}
                    >
                      {log.category}:
                    </span>{' '}
                    <span>{log.message}</span>
                  </div>
                );
              })
            )}
          </div>
        )}
      </div>
    </div>
  );

  return (
    <div
      ref={containerRef}
      className={`h-screen w-screen overflow-hidden flex bg-slate-50 dark:bg-slate-950 text-slate-900 dark:text-slate-100 ${
        draggingSide ? 'select-none cursor-col-resize' : ''
      }`}
    >
      {/* CỘT TRÁI (Desktop - mặc định 20%, kéo giãn được) */}
      <aside
        data-testid="left-column"
        style={leftCollapsed ? undefined : { width: `${leftPct}%` }}
        className={`hidden xl:block shrink-0 h-full border-r border-slate-200 dark:border-slate-800 ${
          leftCollapsed ? 'xl:w-16' : ''
        }`}
      >
        {LeftContent(leftCollapsed)}
      </aside>

      {/* THANH KÉO GIÃN TRÁI <-> GIỮA */}
      {!leftCollapsed && (
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label="Kéo giãn cột trái"
          title="Kéo để chỉnh độ rộng (Double-click để đặt lại 15%)"
          onMouseDown={() => setDraggingSide('left')}
          onDoubleClick={() => setLeftPct(DEFAULT_LEFT_PCT)}
          className="hidden xl:block w-1 hover:w-1.5 bg-transparent hover:bg-accent/60 cursor-col-resize transition-colors shrink-0 z-10"
        />
      )}

      {/* CỘT TRÁI DRAWER (Mobile / Tablet < 1280px) */}
      {mobileLeftOpen && (
        <div className="fixed inset-0 z-40 flex xl:hidden">
          <div className="w-64 h-full shadow-xl">{LeftContent(false)}</div>
          <div className="flex-1 bg-black/40" onClick={() => setMobileLeftOpen(false)} />
        </div>
      )}

      {/* CỘT GIỮA (Mặc định 60%, tự co giãn theo 2 cột bên) */}
      <main data-testid="center-column" className="flex-1 min-w-0 h-full flex flex-col">
        {/* Sticky Topbar */}
        <header className="h-14 px-4 bg-white dark:bg-slate-900 border-b border-slate-200 dark:border-slate-800 flex items-center justify-between gap-3 shrink-0">
          <div className="flex items-center gap-2 min-w-0">
            <button
              onClick={() => setMobileLeftOpen(true)}
              className="xl:hidden p-1.5 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800"
              aria-label="Mở menu"
            >
              <Menu className="h-5 w-5" />
            </button>
            <button
              onClick={() => setLeftCollapsed((v) => !v)}
              title={leftCollapsed ? 'Mở rộng menu trái' : 'Thu gọn menu trái'}
              aria-label="Thu gọn menu trái"
              className="hidden xl:inline-flex p-1.5 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              {leftCollapsed ? <ChevronRight className="h-4 w-4" /> : <ChevronLeft className="h-4 w-4" />}
            </button>
            <h1 className="text-base font-bold truncate">{activeTitle}</h1>
          </div>

          <div className="flex items-center gap-2">
            <div className="hidden md:flex items-center gap-2 px-2.5 py-1.5 rounded-lg bg-slate-100 dark:bg-slate-800 text-xs text-slate-500 w-52">
              <Search className="h-3.5 w-3.5" />
              <span>Tìm nhanh (Ctrl+K)...</span>
            </div>

            {onQuickPullEmployees && (
              <button
                onClick={onQuickPullEmployees}
                disabled={quickPullingEmployees}
                title="Tải nhân viên từ tất cả MCC đang kích hoạt"
                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-accent text-accent hover:bg-accent-soft text-xs font-semibold disabled:opacity-50"
              >
                <Users className={`h-3.5 w-3.5 ${quickPullingEmployees ? 'animate-pulse' : ''}`} />
                <span className="hidden sm:inline">{quickPullingEmployees ? 'Đang tải NV...' : 'Tải NV'}</span>
              </button>
            )}

            {onQuickPullLogs && (
              <button
                onClick={onQuickPullLogs}
                disabled={quickPullingLogs}
                title="Tải dữ liệu chấm công từ tất cả MCC đang kích hoạt"
                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-white text-xs font-semibold disabled:opacity-50"
              >
                <Download className={`h-3.5 w-3.5 ${quickPullingLogs ? 'animate-pulse' : ''}`} />
                <span className="hidden sm:inline">{quickPullingLogs ? 'Đang tải công...' : 'Tải công'}</span>
              </button>
            )}

            <button
              onClick={() => setMobileRightOpen(true)}
              className="xl:hidden relative p-1.5 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800"
              aria-label="Mở thông báo"
            >
              <Bell className="h-5 w-5" />
              {unreadCount > 0 && (
                <span className="absolute -top-0.5 -right-0.5 h-4 w-4 rounded-full bg-rose-500 text-white text-[10px] flex items-center justify-center">
                  {unreadCount}
                </span>
              )}
            </button>

            <button
              onClick={() => setRightHidden((v) => !v)}
              title={rightHidden ? 'Hiện cột thông báo' : 'Ẩn cột thông báo'}
              aria-label="Ẩn/Hiện cột thông báo"
              className="hidden xl:inline-flex p-1.5 rounded-md hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <Bell className="h-4 w-4" />
            </button>
          </div>
        </header>

        {/* Vùng nội dung chính cuộn độc lập */}
        <div className="flex-1 overflow-y-auto thin-scroll p-4 md:p-5">{children}</div>
      </main>

      {/* THANH KÉO GIÃN GIỮA <-> PHẢI */}
      {!rightHidden && (
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label="Kéo giãn cột phải"
          title="Kéo để chỉnh độ rộng (Double-click để đặt lại 15%)"
          onMouseDown={() => setDraggingSide('right')}
          onDoubleClick={() => setRightPct(DEFAULT_RIGHT_PCT)}
          className="hidden xl:block w-1 hover:w-1.5 bg-transparent hover:bg-accent/60 cursor-col-resize transition-colors shrink-0 z-10"
        />
      )}

      {/* CỘT PHẢI (Desktop - mặc định 20%, kéo giãn được) */}
      <aside
        data-testid="right-column"
        style={rightHidden ? undefined : { width: `${rightPct}%` }}
        className={`hidden xl:block shrink-0 h-full border-l border-slate-200 dark:border-slate-800 ${
          rightHidden ? 'xl:hidden' : ''
        }`}
      >
        {RightContent}
      </aside>

      {/* CỘT PHẢI DRAWER (Mobile / Tablet < 1280px) */}
      {mobileRightOpen && (
        <div className="fixed inset-0 z-40 flex justify-end xl:hidden">
          <div className="flex-1 bg-black/40" onClick={() => setMobileRightOpen(false)} />
          <div className="w-80 h-full shadow-xl relative">
            <button
              onClick={() => setMobileRightOpen(false)}
              className="absolute top-3 right-3 z-10 p-1 rounded bg-slate-200 dark:bg-slate-800"
              aria-label="Đóng panel phải"
            >
              <X className="h-4 w-4" />
            </button>
            {RightContent}
          </div>
        </div>
      )}
    </div>
  );
};
