import React, { useCallback, useEffect, useRef, useState } from 'react';
import { Box, IconButton, Typography } from '@mui/material';
import { ThemeProvider, createTheme } from '@mui/material/styles';
import { invoke } from '@tauri-apps/api/core';
import MinimizeIcon from '@mui/icons-material/Minimize';
import CropSquareIcon from '@mui/icons-material/CropSquare';
import FilterNoneIcon from '@mui/icons-material/FilterNone';
import CloseIcon from '@mui/icons-material/Close';

declare global {
  interface Window {
    __OMNI_DECORATION__?: {
      mainLabel: string;
      title: string;
      icon: string | null;
    };
  }
}

const PANEL_HEIGHT = 24;

const theme = createTheme({
  palette: { mode: 'dark' },
  typography: {
    fontFamily: 'system-ui, -apple-system, "Segoe UI", sans-serif',
  },
});

type WindowState = {
  title: string;
  icon: string | null;
  maximized: boolean;
  minimized: boolean;
  focused: boolean;
};

type Bounds = { x: number; y: number; width: number; height: number };

const isWindows =
  typeof navigator !== 'undefined' && /Windows/i.test(navigator.userAgent);

export default function DecorationPanel() {
  const cfg = window.__OMNI_DECORATION__;
  const mainLabel = cfg?.mainLabel ?? '';
  const fallbackIcon = cfg?.icon ?? null;

  const [title, setTitle] = useState(cfg?.title ?? '');
  const [icon, setIcon] = useState(fallbackIcon);
  const [maximized, setMaximized] = useState(false);
  const [initialStateLoaded, setInitialStateLoaded] = useState(false);
  const [nativeWindowShown, setNativeWindowShown] = useState(false);
  const iconRef = useRef<HTMLImageElement>(null);
  const readyRef = useRef(false);

  // ---------- опрос состояния ----------
  useEffect(() => {
    if (!mainLabel) return;
    let alive = true;

    const tick = async () => {
      try {
        const s = await invoke<WindowState>('decoration_state', { mainLabel });
        if (!alive) return;
        // setState байлит на равных примитивах — лишних ререндеров не будет
        setTitle(s.title);
        setIcon(s.icon ?? fallbackIcon);
        setMaximized(!!s.maximized);
        setInitialStateLoaded(true);
      } catch {
        /* окно уже закрыто — молча выходим */
      }
    };

    void tick();
    const timer = setInterval(tick, 300);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, [fallbackIcon, mainLabel]);

  useEffect(() => {
    if (!mainLabel || !initialStateLoaded || readyRef.current) return;
    let active = true;
    let retryTimer: number | undefined;

    const showWhenReady = async () => {
      await document.fonts.ready;
      if (icon && iconRef.current) {
        try {
          await iconRef.current.decode();
        } catch (error) {
          console.warn('[decoration] titlebar icon could not be decoded', error);
        }
      }
      await new Promise<void>((resolve) => {
        window.requestAnimationFrame(() => {
          window.requestAnimationFrame(() => resolve());
        });
      });
      if (!active) return;

      try {
        await invoke('decoration_ready', { mainLabel });
        readyRef.current = true;
        setNativeWindowShown(true);
      } catch (error) {
        console.error('[decoration] could not show titlebar', error);
        retryTimer = window.setTimeout(() => void showWhenReady(), 500);
      }
    };

    void showWhenReady();
    return () => {
      active = false;
      if (retryTimer !== undefined) window.clearTimeout(retryTimer);
    };
  }, [icon, initialStateLoaded, mainLabel]);

  // ---------- move / resize ----------
  const startDrag = useCallback(
    async (kind: 'move' | 'resize', dir: string | null, ev: React.PointerEvent) => {
      if (ev.button !== 0) return;
      ev.preventDefault();
      ev.stopPropagation();

      try {
        const res = await invoke<{ bounds?: Bounds }>(
          kind === 'move' ? 'decoration_start_move' : 'decoration_start_resize',
          kind === 'move' ? { mainLabel } : { mainLabel, direction: dir },
        );

        // Windows: invoke блокируется нативно до отпускания мыши — ничего не делаем.
        // Не-Windows: бэкенд вернул стартовые границы — тащим в JS.
        if (!isWindows && res?.bounds) {
          const bounds = res.bounds;
          const startX = ev.screenX;
          const startY = ev.screenY;
          const target = ev.currentTarget as HTMLElement;
          const pointerId = ev.pointerId;

          const onMove = (e: PointerEvent) => {
            let { x, y, width, height } = bounds;
            const dx = e.screenX - startX;
            const dy = e.screenY - startY;

            if (kind === 'move') {
              x += dx;
              y += dy;
            } else if (dir) {
              if (dir.includes('n')) {
                y += dy;
                height -= dy;
              }
              if (dir.includes('s')) height += dy;
              if (dir.includes('w')) {
                x += dx;
                width -= dx;
              }
              if (dir.includes('e')) width += dx;
            }

            void invoke('set_program_window_bounds', {
              label: mainLabel,
              x,
              y,
              width: Math.max(80, width),
              height: Math.max(60, height),
            });
          };

          const onUp = () => {
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', onUp);
            try {
              target.releasePointerCapture(pointerId);
            } catch {
              /* noop */
            }
          };

          try {
            target.setPointerCapture(pointerId);
          } catch {
            /* noop */
          }
          window.addEventListener('pointermove', onMove);
          window.addEventListener('pointerup', onUp);
        }
      } catch (err) {
        console.error('[decoration] startDrag', err);
      }
    },
    [mainLabel],
  );

  const onTitlebarPointerDown = (e: React.PointerEvent) => {
    if ((e.target as HTMLElement).closest('[data-no-drag]')) return;
    void startDrag('move', null, e);
  };

  const onResizeDown =
    (dir: string) => (e: React.PointerEvent) => {
      void startDrag('resize', dir, e);
    };

  // ---------- кнопки ----------
  const minimize = () => void invoke('decoration_minimize', { mainLabel });
  const toggleMax = () => void invoke('decoration_toggle_maximize', { mainLabel });
  const close = () => void invoke('decoration_close', { mainLabel });

  return (
    <ThemeProvider theme={theme}>
      <Box
        onPointerDown={onTitlebarPointerDown}
        sx={{
          position: 'fixed',
          inset: 0,
          height: PANEL_HEIGHT,
          visibility: nativeWindowShown ? 'visible' : 'hidden',
          display: 'flex',
          alignItems: 'center',
          gap: '4px',
          pl: '6px',
          pr: '2px',
          bgcolor: 'rgba(0,0,0,0)',
          color: '#ffffff',
          fontFamily: 'system-ui, -apple-system, "Segoe UI", sans-serif',
          fontSize: 11,
          userSelect: 'none',
          cursor: 'default',
          overflow: 'hidden',
        }}
      >
        <Box
          component="img"
          ref={iconRef}
          src={icon ?? undefined}
          alt=""
          sx={{
            width: icon ? 14 : 0,
            height: icon ? 14 : 0,
            objectFit: 'contain',
            flexShrink: 0,
            pointerEvents: 'none',
          }}
        />

        <Typography
          noWrap
          sx={{
            flex: 1,
            fontSize: 11,
            lineHeight: `${PANEL_HEIGHT}px`,
            color: 'inherit',
            pointerEvents: 'none',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
          }}
        >
          {title}
        </Typography>

        <Box
          data-no-drag
          sx={{
            display: 'flex',
            gap: '1px',
            alignItems: 'center',
            flexShrink: 0,
            position: 'relative',
            zIndex: 20,
          }}
        >
          <ControlButton title="Свернуть" onClick={minimize}>
            <MinimizeIcon sx={{ fontSize: 12 }} />
          </ControlButton>
          <ControlButton
            title={maximized ? 'Восстановить' : 'Развернуть'}
            onClick={toggleMax}
          >
            {maximized ? (
              <FilterNoneIcon sx={{ fontSize: 11 }} />
            ) : (
              <CropSquareIcon sx={{ fontSize: 11 }} />
            )}
          </ControlButton>
          <ControlButton title="Закрыть" onClick={close} danger>
            <CloseIcon sx={{ fontSize: 13 }} />
          </ControlButton>
        </Box>

        {/* Resize-ручки. Не рендерим при maximized. */}
        {!maximized && (
          <>
            <Box
              data-no-drag
              onPointerDown={onResizeDown('n')}
              sx={{
                position: 'absolute',
                top: 0,
                left: 10,
                right: 10,
                height: 4,
                cursor: 'ns-resize',
                zIndex: 10,
              }}
            />
            <Box
              data-no-drag
              onPointerDown={onResizeDown('nw')}
              sx={{
                position: 'absolute',
                top: 0,
                left: 0,
                width: 8,
                height: 8,
                cursor: 'nwse-resize',
                zIndex: 10,
              }}
            />
            <Box
              data-no-drag
              onPointerDown={onResizeDown('ne')}
              sx={{
                position: 'absolute',
                top: 0,
                right: 0,
                width: 8,
                height: 8,
                cursor: 'nesw-resize',
                zIndex: 10,
              }}
            />
            <Box
              data-no-drag
              onPointerDown={onResizeDown('w')}
              sx={{
                position: 'absolute',
                top: 8,
                bottom: 8,
                left: 0,
                width: 4,
                cursor: 'ew-resize',
                zIndex: 10,
              }}
            />
            <Box
              data-no-drag
              onPointerDown={onResizeDown('e')}
              sx={{
                position: 'absolute',
                top: 8,
                bottom: 8,
                right: 0,
                width: 4,
                cursor: 'ew-resize',
                zIndex: 10,
              }}
            />
            <Box
              data-no-drag
              onPointerDown={onResizeDown('s')}
              sx={{
                position: 'absolute',
                bottom: 0,
                left: 10,
                right: 10,
                height: 4,
                cursor: 'ns-resize',
                zIndex: 10,
              }}
            />
            <Box
              data-no-drag
              onPointerDown={onResizeDown('sw')}
              sx={{
                position: 'absolute',
                bottom: 0,
                left: 0,
                width: 8,
                height: 8,
                cursor: 'nesw-resize',
                zIndex: 10,
              }}
            />
            <Box
              data-no-drag
              onPointerDown={onResizeDown('se')}
              sx={{
                position: 'absolute',
                bottom: 0,
                right: 0,
                width: 8,
                height: 8,
                cursor: 'nwse-resize',
                zIndex: 10,
              }}
            />
          </>
        )}
      </Box>
    </ThemeProvider>
  );
}

// ---------- маленькая кнопка-иконка ----------
function ControlButton({
  children,
  onClick,
  title,
  danger,
}: {
  children: React.ReactNode;
  onClick: () => void;
  title: string;
  danger?: boolean;
}) {
  return (
    <IconButton
      title={title}
      aria-label={title}
      onClick={onClick}
      onPointerDown={(e) => e.stopPropagation()}
      sx={{
        width: 22,
        height: 22,
        minWidth: 22,
        minHeight: 22,
        borderRadius: '4px',
        p: 0,
        color: 'inherit',
        bgcolor: 'transparent',
        '&:hover': {
          bgcolor: danger ? '#e11d48' : 'rgba(255,255,255,0.14)',
        },
        '& svg': { pointerEvents: 'none' },
      }}
    >
      {children}
    </IconButton>
  );
}