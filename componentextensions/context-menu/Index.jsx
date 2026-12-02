import SettingsApp from '../../src/componentextensions/shared/SettingsApp.jsx';
import { mountComponentExtension } from '../../src/componentextensions/shared/mount.jsx';

const settings = [
  { key: 'enableDefaultContextMenu', label: 'Показывать стандартное контекстное меню' },
  { key: 'enableSiteContextMenu', label: 'Добавить пункт «Показать меню сайта»' },
];

export default function App() {
  return (
    <SettingsApp
      title="Контекстное меню"
      description="Настройте действия, доступные в контекстном меню страниц."
      settings={settings}
    />
  );
}

mountComponentExtension(App);
