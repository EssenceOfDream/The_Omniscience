import test from 'node:test';
import assert from 'node:assert/strict';
import getNativeAppLaunchTarget from './getNativeAppLaunchTarget.mjs';

test('resolves an available UWP app to its original App User Model ID', async () => {
  const appUserModelId = 'Microsoft.WindowsCalculator_8wekyb3d8bbwe!App';
  const context = {
    platform: 'win32',
    nativeApps: [{
      id: `native:uwp:${appUserModelId.toLowerCase()}`,
      launchType: 'uwp',
      launchTarget: appUserModelId,
    }],
  };

  assert.equal(await getNativeAppLaunchTarget({
    id: `native:uwp:${appUserModelId.toLowerCase()}`,
  }, context), appUserModelId);
  await assert.rejects(
    getNativeAppLaunchTarget({ id: 'native:uwp:missing' }, context),
    /no longer available/,
  );
});
