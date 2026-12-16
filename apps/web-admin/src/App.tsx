import React, { useEffect, useState } from 'react';
import { ThemeProvider } from './app/ThemeProvider';
import { ToastProvider, useToast } from './app/ToastProvider';
import { SseProvider } from './app/SseProvider';
import { LoginPage } from './features/auth/LoginPage';
import { AttendancePage } from './features/attendance/AttendancePage';
import { BackupsPage } from './features/backups/BackupsPage';
import { DashboardPage } from './features/dashboard/DashboardPage';
import { DepartmentsPage } from './features/departments/DepartmentsPage';
import { DevicesPage } from './features/devices/DevicesPage';
import { EmployeesPage } from './features/employees/EmployeesPage';
import { ReportsPage } from './features/reports/ReportsPage';
import { SettingsPage } from './features/settings/SettingsPage';
import { NavKey, ThreeColumnLayout } from './layouts/ThreeColumnLayout';
import { apiFetch, clearAuthSession, getSavedUser, SystemSettings, UserProfile } from './lib/api';
import { DeviceItem } from './features/devices/DevicesPage';

const MainApp: React.FC = () => {
  const { pushToast } = useToast();
  const [user, setUser] = useState<UserProfile | null>(() => getSavedUser());
  const [activeNav, setActiveNav] = useState<NavKey>('dashboard');
  const [companyName, setCompanyName] = useState('Công ty Mặc định');
  const [quickPullingEmployees, setQuickPullingEmployees] = useState(false);
  const [quickPullingLogs, setQuickPullingLogs] = useState(false);

  useEffect(() => {
    const onUnauth = () => {
      setUser(null);
      pushToast('Phiên đăng nhập hết hạn, vui lòng đăng nhập lại', 'warning');
    };
    window.addEventListener('cc:unauthorized', onUnauth);
    return () => window.removeEventListener('cc:unauthorized', onUnauth);
  }, [pushToast]);

  useEffect(() => {
    if (!user) return;
    apiFetch<SystemSettings>('/settings')
      .then((s) => {
        if (s.company_name) setCompanyName(s.company_name);
      })
      .catch(() => {});
  }, [user]);

  const handleLogout = () => {
    clearAuthSession();
    setUser(null);
    pushToast('Đã đăng xuất', 'info');
  };

  const handleQuickPullEmployees = async () => {
    setQuickPullingEmployees(true);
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
    } catch (err) {
      pushToast('Tải nhân viên thất bại', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setQuickPullingEmployees(false);
    }
  };

  const handleQuickPullLogs = async () => {
    setQuickPullingLogs(true);
    try {
      const res = await apiFetch<{ message?: string }>('/devices/pull-all-logs', { method: 'POST' });
      pushToast(res?.message || 'Đã bắt đầu tải công lần lượt từng máy chấm công', 'info');
    } catch (err) {
      pushToast('Không thể tải công từ MCC', 'error', err instanceof Error ? err.message : String(err));
    } finally {
      setQuickPullingLogs(false);
    }
  };

  if (!user) {
    return (
      <SseProvider isAuthenticated={false}>
        <LoginPage
          onSuccess={(u) => {
            setUser(u);
            pushToast(`Xin chào ${u.full_name}`, 'success');
          }}
        />
      </SseProvider>
    );
  }

  return (
    <SseProvider isAuthenticated={true}>
      <ThreeColumnLayout
        user={user}
        companyName={companyName}
        activeNav={activeNav}
        onSelectNav={setActiveNav}
        onLogout={handleLogout}
        onQuickPullEmployees={handleQuickPullEmployees}
        onQuickPullLogs={handleQuickPullLogs}
        quickPullingEmployees={quickPullingEmployees}
        quickPullingLogs={quickPullingLogs}
      >
        {activeNav === 'dashboard' ? (
          <DashboardPage onNavigate={setActiveNav} />
        ) : activeNav === 'devices' ? (
          <DevicesPage />
        ) : activeNav === 'departments' ? (
          <DepartmentsPage />
        ) : activeNav === 'employees' ? (
          <EmployeesPage user={user} />
        ) : activeNav === 'attendance' ? (
          <AttendancePage />
        ) : activeNav === 'reports' ? (
          <ReportsPage />
        ) : activeNav === 'backups' ? (
          <BackupsPage user={user} />
        ) : (
          <SettingsPage user={user} onCompanyUpdated={(name) => setCompanyName(name)} />
        )}
      </ThreeColumnLayout>
    </SseProvider>
  );
};

export const App: React.FC = () => {
  return (
    <ThemeProvider>
      <ToastProvider>
        <MainApp />
      </ToastProvider>
    </ThemeProvider>
  );
};

export default App;
