import { APP_USER_MODEL_ID_PATTERN } from './app-user-model-id-pattern.mjs';

export function isWindowsUwpAppUserModelId(value) {
  return typeof value === 'string' && APP_USER_MODEL_ID_PATTERN.test(value);
}
