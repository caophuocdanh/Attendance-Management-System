import { describe, it, expect, beforeEach } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import { ThemeProvider } from '../app/ThemeProvider';
import { ToastProvider } from '../app/ToastProvider';
import { SseProvider } from '../app/SseProvider';
import { ThreeColumnLayout } from '../layouts/ThreeColumnLayout';

describe('Stage 3: 3-Column Layout (15-65-20 Resizable) & Theme Engine', () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.classList.remove('dark');
    document.documentElement.removeAttribute('data-accent');
  });

  const renderLayout = () =>
    render(
      <ThemeProvider>
        <ToastProvider>
          <SseProvider isAuthenticated={false}>
            <ThreeColumnLayout
              user={{
                id: 'u1',
                username: 'admin',
                full_name: 'Admin Test',
                role: 'admin',
                is_active: true,
              }}
              companyName="Công ty ABC"
              activeNav="dashboard"
              onSelectNav={() => {}}
              onLogout={() => {}}
            >
              <div>Nội dung chính</div>
            </ThreeColumnLayout>
          </SseProvider>
        </ToastProvider>
      </ThemeProvider>
    );

  it('TC-S3-01: Hiển thị đủ 3 cột tỷ lệ mặc định 15-65-20, có thanh kéo giãn & thu gọn', () => {
    renderLayout();
    const left = screen.getByTestId('left-column');
    const center = screen.getByTestId('center-column');
    const right = screen.getByTestId('right-column');

    expect(left).toBeInTheDocument();
    expect(center).toBeInTheDocument();
    expect(right).toBeInTheDocument();
    expect(left.style.width).toBe('15%');
    expect(right.style.width).toBe('20%');

    // Có 2 thanh kéo giãn
    expect(screen.getByLabelText('Kéo giãn cột trái')).toBeInTheDocument();
    expect(screen.getByLabelText('Kéo giãn cột phải')).toBeInTheDocument();

    // Thu gọn cột trái
    fireEvent.click(screen.getByLabelText('Thu gọn menu trái'));
    expect(left.className).toContain('xl:w-16');

    // Ẩn cột phải
    fireEvent.click(screen.getByLabelText('Ẩn/Hiện cột thông báo'));
    expect(right.className).toContain('xl:hidden');
  });

  it('TC-S3-02: Đổi Dark Mode và màu chủ đạo sang Đỏ tức thì', () => {
    renderLayout();

    fireEvent.click(screen.getByLabelText('Đổi giao diện Sáng/Tối'));
    expect(document.documentElement.classList.contains('dark')).toBe(true);

    fireEvent.click(screen.getByLabelText('Chọn màu chủ đạo'));
    fireEvent.click(screen.getByLabelText('Chọn màu Đỏ'));
    expect(document.documentElement.getAttribute('data-accent')).toBe('red');
  });
});
