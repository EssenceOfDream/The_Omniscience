import SettingsApp from '../../src/componentextensions/shared/SettingsApp.jsx';
import { mountComponentExtension } from '../../src/componentextensions/shared/mount.jsx';

export default function App() {
  return (
    <SettingsApp
      title="Смена раскладки"
      description="Добавляет преобразование выделенного текста в контекстное меню."
      settings={[
        { key: 'enableLayoutSwap', label: 'Включить пункт «Поменять раскладку»' },
      ]}
    />
  );
}

mountComponentExtension(App);
