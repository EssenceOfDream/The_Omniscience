import SettingsApp from '../../src/componentextensions/shared/SettingsApp.jsx';
import { mountComponentExtension } from '../../src/componentextensions/shared/mount.jsx';

export default function App() {
  return (
    <SettingsApp
      title="Инструменты видео"
      description="Находите видео, включая элементы внутри Shadow DOM, и запускайте картинку-в-картинке."
      settings={[
        { key: 'enablePictureInPicture', label: 'Добавить действие «Картинка в картинке»' },
      ]}
    />
  );
}

mountComponentExtension(App);
