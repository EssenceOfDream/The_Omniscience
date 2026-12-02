import SettingsApp from '../../src/componentextensions/shared/SettingsApp.jsx';
import { mountComponentExtension } from '../../src/componentextensions/shared/mount.jsx';

export default function App() {
  return (
    <SettingsApp
      title="Шифрование сообщений"
      description="Управляйте ключами и режимами обработки сообщений. Ключи сохраняются в storage этого componentextension."
      settings={[
        { key: 'encryptEnabled', label: 'Шифровать исходящие сообщения' },
        { key: 'encryptKey', label: 'Ключ шифрования', type: 'string' },
        { key: 'decryptEnabled', label: 'Расшифровывать входящие сообщения' },
        { key: 'decryptKey', label: 'Ключ расшифровки', type: 'string' },
        { key: 'protectInput', label: 'Защищать поля ввода' },
      ]}
    />
  );
}

mountComponentExtension(App);
