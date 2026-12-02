export function resolveSettingValues(settings, stored, defaults) {
  return Object.fromEntries(settings.map(({ key, type = 'boolean' }) => {
    if (Object.hasOwn(stored, key)) return [key, stored[key]];
    if (Object.hasOwn(defaults, key)) return [key, defaults[key]];
    return [key, type === 'string' ? '' : false];
  }));
}
