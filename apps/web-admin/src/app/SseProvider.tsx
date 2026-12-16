import React, { createContext, useCallback, useContext, useEffect, useState } from 'react';
import { apiFetch, getAccessToken, NotificationItem, SystemLogItem } from '../lib/api';
import { formatTimeVN } from '../lib/dateTime';
import { useToast } from './ToastProvider';

export interface SyncJobProgress {
  job_id: string;
  job_type: string;
  device_name: string;
  current: number;
  total: number;
  added: number;
  skipped: number;
  errors: number;
  status: 'running' | 'completed' | 'cancelled' | 'error';
}

export interface LiveCheckinItem {
  employee_name: string;
  enroll_id: number;
  device_name: string;
  punch_time: string;
  verify_mode: string;
}

export interface ErrorLogEntry {
  time: string;
  category: string;
  message: string;
}

interface SseContextValue {
  connected: boolean;
  notifications: NotificationItem[];
  unreadCount: number;
  liveCheckins: LiveCheckinItem[];
  syncJobs: SyncJobProgress[];
  errorLogs: ErrorLogEntry[];
  refreshNotifications: () => Promise<void>;
  markAllRead: () => Promise<void>;
}

const SseContext = createContext<SseContextValue | null>(null);

function safeParseSse<T>(raw: string): T | null {
  try {
    const parsed = JSON.parse(raw);
    return (parsed?.data ?? null) as T | null;
  } catch {
    return null;
  }
}

export const SseProvider: React.FC<{ isAuthenticated: boolean; children: React.ReactNode }> = ({
  isAuthenticated,
  children,
}) => {
  const { pushToast } = useToast();
  const [connected, setConnected] = useState(false);
  const [notifications, setNotifications] = useState<NotificationItem[]>([]);
  const [unreadCount, setUnreadCount] = useState(0);
  const [liveCheckins, setLiveCheckins] = useState<LiveCheckinItem[]>([]);
  const [syncJobs, setSyncJobs] = useState<SyncJobProgress[]>([]);
  const [errorLogs, setErrorLogs] = useState<ErrorLogEntry[]>([]);
  const [tokenVersion, setTokenVersion] = useState(0);

  useEffect(() => {
    const onRefreshed = () => setTokenVersion((v) => v + 1);
    window.addEventListener('cc:token-refreshed', onRefreshed);
    return () => window.removeEventListener('cc:token-refreshed', onRefreshed);
  }, []);

  const refreshNotifications = useCallback(async () => {
    if (!isAuthenticated) return;
    try {
      const res = await apiFetch<{ unread_count: number; items: NotificationItem[] }>('/notifications');
      setNotifications(res.items);
      setUnreadCount(res.unread_count);
    } catch {
      // Bỏ qua nếu chưa đăng nhập hoặc mạng tạm ngắt
    }
  }, [isAuthenticated]);

  const markAllRead = useCallback(async () => {
    if (!isAuthenticated) return;
    await apiFetch('/notifications/mark-read', {
      method: 'POST',
      body: JSON.stringify({ notification_ids: [], mark_all: true }),
    });
    setUnreadCount(0);
    setNotifications((prev) => prev.map((n) => ({ ...n, is_read: true })));
  }, [isAuthenticated]);

  useEffect(() => {
    if (!isAuthenticated) return;
    refreshNotifications();
    apiFetch<SystemLogItem[]>('/logs?limit=30')
      .then((logs) => {
        setErrorLogs(
          logs.map((l) => ({
            time: formatTimeVN(l.created_at),
            category: l.category,
            message: l.message,
          }))
        );
      })
      .catch(() => {});
  }, [isAuthenticated, refreshNotifications]);

  useEffect(() => {
    const token = getAccessToken();
    if (!isAuthenticated || !token || typeof EventSource === 'undefined') return;

    const es = new EventSource(`/api/v1/events?token=${encodeURIComponent(token)}`);
    es.onopen = () => setConnected(true);
    es.onerror = () => {
      setConnected(false);
      // Nếu access_token hết hạn, gọi /auth/me để kích hoạt refresh token & nối lại SSE
      apiFetch('/auth/me').catch(() => {});
    };

    es.addEventListener('checkin_live', (ev) => {
      const data = safeParseSse<LiveCheckinItem>((ev as MessageEvent).data);
      if (data) setLiveCheckins((prev) => [data, ...prev].slice(0, 30));
    });

    es.addEventListener('sync_progress', (ev) => {
      const job = safeParseSse<SyncJobProgress>((ev as MessageEvent).data);
      if (!job) return;
      setSyncJobs((prev) => {
        const idx = prev.findIndex((j) => j.job_id === job.job_id);
        if (idx >= 0) {
          const copy = [...prev];
          copy[idx] = job;
          return copy;
        }
        return [job, ...prev];
      });
      if (job.status === 'completed') {
        pushToast(
          `Hoàn tất ${job.job_type} (${job.device_name})`,
          'success',
          `Tổng: ${job.total} | Mới: ${job.added} | Trùng: ${job.skipped} | Lỗi: ${job.errors}`
        );
      } else if (job.status === 'error') {
        pushToast(
          `Lỗi ${job.job_type} (${job.device_name})`,
          'error',
          'Kiểm tra tab Nhật ký ở cột phải để xem chi tiết lỗi'
        );
      } else if (job.status === 'cancelled') {
        pushToast(`Đã hủy ${job.job_type} (${job.device_name})`, 'warning');
      }
    });

    es.addEventListener('error_log', (ev) => {
      const entry = safeParseSse<ErrorLogEntry>((ev as MessageEvent).data);
      if (entry) setErrorLogs((prev) => [entry, ...prev].slice(0, 50));
    });

    es.addEventListener('notification_new', (ev) => {
      const notif = safeParseSse<NotificationItem>((ev as MessageEvent).data);
      if (!notif) return;
      setNotifications((prev) => [notif, ...prev]);
      setUnreadCount((c) => c + 1);
      pushToast(notif.title, notif.level === 'error' ? 'error' : 'info', notif.message);
    });

    return () => {
      es.close();
      setConnected(false);
    };
  }, [isAuthenticated, pushToast, tokenVersion]);

  return (
    <SseContext.Provider
      value={{
        connected,
        notifications,
        unreadCount,
        liveCheckins,
        syncJobs,
        errorLogs,
        refreshNotifications,
        markAllRead,
      }}
    >
      {children}
    </SseContext.Provider>
  );
};

export function useSse() {
  const ctx = useContext(SseContext);
  if (!ctx) throw new Error('useSse phải nằm trong SseProvider');
  return ctx;
}
