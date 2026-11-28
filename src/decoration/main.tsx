// src/decoration/main.tsx
import React from 'react';
import { createRoot } from 'react-dom/client';
import CssBaseline from '@mui/material/CssBaseline';
import DecorationPanel from './DecorationPanel.tsx';

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <CssBaseline />
    <DecorationPanel />
  </React.StrictMode>,
);