import { createRoot } from 'react-dom/client';

export function mountComponentExtension(App) {
  const rootElement = document.getElementById('root');
  if (!rootElement) {
    throw new Error('Componentextension root element "#root" was not found.');
  }
  createRoot(rootElement).render(<App />);
}
