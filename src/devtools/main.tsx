import React from 'react';
import { createRoot } from 'react-dom/client';
import OmniDevTools from './OmniDevTools';
import './devtools.css';

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <OmniDevTools />
  </React.StrictMode>,
);
