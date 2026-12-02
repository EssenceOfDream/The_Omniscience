import SettingsApp from '../../src/componentextensions/shared/SettingsApp.jsx';
import { mountComponentExtension } from '../../src/componentextensions/shared/mount.jsx';

export default function App() {
  return (
    <SettingsApp
      title="Google Images"
      description="Настройте поведение панели просмотра изображений Google."
      settings={[
        { key: 'googleFullscreenImage', label: 'Расширять область просмотра на весь экран' },
        { key: 'googleHideExtraElements', label: 'Скрывать лишние элементы' },
        { key: 'googleOpenImageDirectly', label: 'Открывать изображение напрямую' },
      ]}
    />
  );
}

mountComponentExtension(App);
