import SettingsApp from '../../src/componentextensions/shared/SettingsApp.jsx';
import { mountComponentExtension } from '../../src/componentextensions/shared/mount.jsx';

export default function App() {
  return (
    <SettingsApp
      title="Ограничения видео"
      description="Выберите, какие атрибуты доступности видео изменять на поддерживаемых страницах."
      settings={[
        { key: 'enablePictureInPicture', label: 'Разрешить картинку-в-картинке' },
        { key: 'enableControlsList', label: 'Показывать кнопку загрузки' },
        { key: 'enableRemotePlayback', label: 'Разрешить удалённое воспроизведение' },
        { key: 'enableXWebkitAirplay', label: 'Разрешить AirPlay' },
      ]}
    />
  );
}

mountComponentExtension(App);
