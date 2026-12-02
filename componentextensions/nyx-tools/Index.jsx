import SettingsApp from '../../src/componentextensions/shared/SettingsApp.jsx';
import { mountComponentExtension } from '../../src/componentextensions/shared/mount.jsx';

export default function App() {
  return (
    <SettingsApp
      title="NYX"
      description="Улучшения панели и просмотра изображений на nyx-app.ru. Настройка распространяется только на указанный сайт."
    />
  );
}

mountComponentExtension(App);
