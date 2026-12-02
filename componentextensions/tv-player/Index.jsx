import {
  Box,
  Card,
  CardActionArea,
  CardContent,
  Chip,
  CssBaseline,
  Stack,
  ThemeProvider,
  Typography,
  createTheme,
} from '@mui/material';
import { mountComponentExtension } from '../../src/componentextensions/shared/mount.jsx';

const theme = createTheme({
  palette: {
    mode: 'dark',
    primary: { main: '#a855f7' },
    background: { default: '#160f20', paper: '#241a31' },
  },
});

const groups = [
  {
    name: 'Федеральные',
    channels: [
      ['Первый канал', 'https://www.1tv.ru/live'],
      ['Матч ТВ', 'https://matchtv.ru/video/channel/matchtv'],
      ['НТВ', 'https://www.ntv.ru/air/'],
      ['Пятый канал', 'https://www.5-tv.ru/online/'],
      ['Карусель', 'https://www.karusel-tv.ru/live'],
      ['ОТР', 'https://otr-online.ru/online/'],
      ['ТВ Центр', 'https://www.tvc.ru/live'],
    ],
  },
  {
    name: 'Развлекательные',
    channels: [
      ['СТС', 'https://ctc.ru/online/'],
      ['ТНТ', 'https://tnt-online.ru/live'],
      ['РЕН ТВ', 'https://ren.tv/'],
      ['Домашний', 'https://domashniy.ru/online'],
      ['ТВ-3', 'https://tv3.ru/live'],
      ['Пятница', 'https://friday.ru/live'],
      ['Звезда', 'https://tvzvezda.ru/video'],
      ['МИР', 'https://mir24.tv/live'],
      ['Муз-ТВ', 'https://muz-tv.ru/online/'],
      ['Спас', 'https://spastv.ru/efir/'],
    ],
  },
  {
    name: 'Другие',
    channels: [
      ['Москва 24', 'https://www.m24.ru/live'],
      ['РБК ТВ', 'https://tv.rbc.ru'],
      ['Известия', 'https://iz.ru/live'],
    ],
  },
];

export default function App() {
  const openChannel = (url) => window.chrome.runtime.sendMessage({
    action: 'openFullscreen',
    url,
  });

  return (
    <ThemeProvider theme={theme}>
      <CssBaseline />
      <Box sx={{ minHeight: '100vh', p: { xs: 2, sm: 3 } }}>
        <Stack spacing={3} sx={{ maxWidth: 1000, mx: 'auto' }}>
          <Box>
            <Typography variant="h4" fontWeight={700}>ТВ</Typography>
            <Typography color="text.secondary">
              Выберите канал, чтобы открыть его в режиме просмотра.
            </Typography>
          </Box>
          {groups.map((group) => (
            <Box key={group.name}>
              <Typography variant="h6" sx={{ mb: 1.5 }}>{group.name}</Typography>
              <Box sx={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))',
                gap: 1.5,
              }}>
                {group.channels.map(([name, url]) => (
                  <Card key={url}>
                    <CardActionArea onClick={() => openChannel(url)}>
                      <CardContent sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                        <Chip label="TV" size="small" color="primary" />
                        <Typography fontWeight={600}>{name}</Typography>
                      </CardContent>
                    </CardActionArea>
                  </Card>
                ))}
              </Box>
            </Box>
          ))}
        </Stack>
      </Box>
    </ThemeProvider>
  );
}

mountComponentExtension(App);
