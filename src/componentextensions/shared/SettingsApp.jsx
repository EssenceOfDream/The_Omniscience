import { useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Card,
  CardContent,
  CircularProgress,
  CssBaseline,
  FormControlLabel,
  Stack,
  Switch,
  TextField,
  ThemeProvider,
  Typography,
  createTheme,
} from '@mui/material';
import { resolveSettingValues } from './settingValues.js';

const theme = createTheme({
  palette: {
    mode: 'dark',
    primary: { main: '#a855f7' },
    background: { default: '#160f20', paper: '#241a31' },
  },
});

export default function SettingsApp({
  title,
  description,
  settings = [],
  actionLabel,
  onAction,
}) {
  const [values, setValues] = useState({});
  const [nodeStatus, setNodeStatus] = useState('Подключение к Node.js…');
  const [rustStatus, setRustStatus] = useState('Подключение к Rust…');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    const storage = window.chrome?.storage?.sync;
    if (!storage) {
      setError('Chrome storage API недоступен в этом окне.');
      setLoading(false);
      return () => { active = false; };
    }

    Promise.all([
      storage.get(settings.map(({ key }) => key)),
      fetch(window.chrome.runtime.getURL('initial_config.json')).then((response) => {
        if (!response.ok) throw new Error(`Could not load componentextension defaults (${response.status})`);
        return response.json();
      }),
    ])
      .then(([stored, defaults]) => {
        if (!defaults || typeof defaults !== 'object' || Array.isArray(defaults)) {
          throw new Error('Componentextension defaults must be a JSON object.');
        }
        if (active) setValues(resolveSettingValues(settings, stored, defaults));
      })
      .catch((cause) => {
        if (active) setError(cause instanceof Error ? cause.message : String(cause));
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    const bridge = window.chrome?.omniscience;
    bridge?.node?.request('health')
      .then((status) => {
        if (active) setNodeStatus(`Node.js ${status.nodeVersion} · ${status.platform}`);
      })
      .catch((cause) => {
        if (active) setNodeStatus(`Node.js: ${cause instanceof Error ? cause.message : String(cause)}`);
      });
    bridge?.rust?.invoke('status')
      .then(() => {
        if (active) setRustStatus('Rust backend подключён');
      })
      .catch((cause) => {
        if (active) setRustStatus(`Rust: ${cause instanceof Error ? cause.message : String(cause)}`);
      });

    return () => { active = false; };
  }, [settings]);

  const updateSetting = (key, value) => {
    setValues((current) => ({ ...current, [key]: value }));
    window.chrome.storage.sync.set({ [key]: value }).catch((cause) => {
      setError(cause instanceof Error ? cause.message : String(cause));
    });
  };

  return (
    <ThemeProvider theme={theme}>
      <CssBaseline />
      <Box sx={{ minHeight: '100vh', p: { xs: 2, sm: 3 }, boxSizing: 'border-box' }}>
        <Stack spacing={2} sx={{ maxWidth: 760, mx: 'auto' }}>
          <Box>
            <Typography variant="h4" fontWeight={700}>{title}</Typography>
            <Typography color="text.secondary" sx={{ mt: 1 }}>{description}</Typography>
          </Box>

          <Card>
            <CardContent>
              {loading ? (
                <Box sx={{ display: 'flex', justifyContent: 'center', p: 2 }}>
                  <CircularProgress size={26} />
                </Box>
              ) : (
                <Stack spacing={2}>
                  {settings.map(({ key, label, description: hint, type = 'boolean' }) => (
                    <Box key={key}>
                      {type === 'string' ? (
                        <TextField
                          fullWidth
                          type={key.toLowerCase().includes('key') ? 'password' : 'text'}
                          label={label}
                          value={values[key] ?? ''}
                          onChange={(event) => updateSetting(key, event.target.value)}
                          helperText={hint}
                        />
                      ) : (
                        <FormControlLabel
                          control={(
                            <Switch
                              checked={Boolean(values[key])}
                              onChange={(event) => updateSetting(key, event.target.checked)}
                            />
                          )}
                          label={label}
                        />
                      )}
                      {hint && type !== 'string' && (
                        <Typography variant="body2" color="text.secondary" sx={{ ml: 7 }}>
                          {hint}
                        </Typography>
                      )}
                    </Box>
                  ))}
                </Stack>
              )}
            </CardContent>
          </Card>

          {actionLabel && (
            <Button variant="contained" onClick={onAction}>
              {actionLabel}
            </Button>
          )}

          {error && <Alert severity="error">{error}</Alert>}
          <Card variant="outlined">
            <CardContent>
              <Typography variant="subtitle2">Интеграции componentextension</Typography>
              <Typography variant="body2" color="text.secondary">{nodeStatus}</Typography>
              <Typography variant="body2" color="text.secondary">{rustStatus}</Typography>
            </CardContent>
          </Card>
        </Stack>
      </Box>
    </ThemeProvider>
  );
}
