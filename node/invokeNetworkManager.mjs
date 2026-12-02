import wifi from 'node-wifi';
import {getDisplaySsid} from '../componentapps/NetworkManager/wifi-encoding.js';

let wifiInitialized = false;

export default async function (channel, args, context) {
  const failure = (error) => ({
    success: false,
    error: error instanceof Error ? error.message : String(error),
  });
  const wifiAdapter = typeof context === 'object' && context?.wifi
    ? context.wifi
    : wifi;
  try {
    if (channel.startsWith('wifi:') && wifiAdapter === wifi && !wifiInitialized) {
      wifiAdapter.init({ iface: null });
      wifiInitialized = true;
    }
    if (channel === 'wifi:scan') {
      const networks = await wifiAdapter.scan();
      return {
        success: true,
        data: networks.map((network) => ({
          ...network,
          displaySsid: getDisplaySsid(network.ssid || ''),
        })),
      };
    }
    if (channel === 'wifi:connect') {
      const [ssid, password = ''] = args;
      if (typeof ssid !== 'string' || !ssid.trim()) return failure(new Error('Не указано имя Wi-Fi сети'));
      await wifiAdapter.connect({ ssid, password });
      return { success: true };
    }
    if (channel === 'wifi:disconnect') {
      await wifiAdapter.disconnect();
      return { success: true };
    }
    if (channel === 'wifi:status') {
      const connections = await wifiAdapter.getCurrentConnections();
      return { success: true, data: connections[0] || null };
    }
    if (channel.startsWith('bluetooth:')) {
      return failure(new Error('Управление Bluetooth-устройствами пока не поддерживается в Tauri'));
    }
  } catch (error) {
    return failure(error);
  }
  throw new Error(`Unsupported NetworkManager channel ${channel}`);
}