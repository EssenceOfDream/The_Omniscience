import { execFileSync } from 'node:child_process';
import process from 'node:process';

function isOmniscienceProcess(entry) {
  const name = String(entry.name || '').split(/[\\/]/).pop().replace(/\.exe$/i, '').toLowerCase();
  if (name === 'the_omniscience' || name === 'omniscience') return true;
  if (name !== 'node' && name !== 'nodejs') return false;
  const commandLine = entry.commandLine || '';
  return /(?:^|[\s"'])--omniscience-internal-start(?:$|[\s"'])/i.test(commandLine)
    || /(?:^|[\s"'\\/])node[\\/](?:startDevFrontend\.mjs|tauri\.mjs["']?\s+dev)(?:$|[\s"'])/i
      .test(commandLine);
}

export function getOmniscienceProcessTerminationOrder(processes, currentPid = process.pid) {
  const processById = new Map(processes.map((entry) => [entry.pid, entry]));
  const protectedIds = new Set([currentPid]);
  let current = processById.get(currentPid);
  while (current && !protectedIds.has(current.parentPid)) {
    protectedIds.add(current.parentPid);
    current = processById.get(current.parentPid);
  }
  const protectedDescendants = [currentPid];
  for (let index = 0; index < protectedDescendants.length; index += 1) {
    const parentPid = protectedDescendants[index];
    for (const entry of processes) {
      if (entry.parentPid === parentPid && !protectedIds.has(entry.pid)) {
        protectedIds.add(entry.pid);
        protectedDescendants.push(entry.pid);
      }
    }
  }
  const pendingIds = processes
    .filter((entry) => !protectedIds.has(entry.pid) && isOmniscienceProcess(entry))
    .map((entry) => entry.pid);
  const selectedIds = new Set(pendingIds);

  for (let index = 0; index < pendingIds.length; index += 1) {
    const parentPid = pendingIds[index];
    for (const entry of processes) {
      if (entry.parentPid === parentPid && !protectedIds.has(entry.pid) && !selectedIds.has(entry.pid)) {
        selectedIds.add(entry.pid);
        pendingIds.push(entry.pid);
      }
    }
  }

  const depthOf = (pid) => {
    let depth = 0;
    let entry = processById.get(pid);
    while (entry && selectedIds.has(entry.parentPid)) {
      depth += 1;
      entry = processById.get(entry.parentPid);
    }
    return depth;
  };
  return [...selectedIds]
    .sort((left, right) => depthOf(right) - depthOf(left))
    .map((pid) => processById.get(pid));
}

function getWindowsProcesses() {
  const script = [
    '[Console]::OutputEncoding = [System.Text.Encoding]::UTF8',
    '$processes = @(Get-CimInstance Win32_Process | ForEach-Object {',
    '[PSCustomObject]@{ pid = [int]$_.ProcessId; parentPid = [int]$_.ParentProcessId; name = [string]$_.Name; commandLine = [string]$_.CommandLine }',
    '})',
    'ConvertTo-Json -InputObject $processes -Compress',
  ].join('; ');
  const output = execFileSync('powershell.exe', [
    '-NoProfile',
    '-NonInteractive',
    '-Command',
    script,
  ], {
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
    windowsHide: true,
  }).trim();
  const parsed = JSON.parse(output || '[]');
  return (Array.isArray(parsed) ? parsed : [parsed]).map((entry) => ({
    pid: Number(entry.pid),
    parentPid: Number(entry.parentPid),
    name: String(entry.name || ''),
    commandLine: String(entry.commandLine || ''),
  }));
}

function getUnixProcesses() {
  const output = execFileSync('ps', ['-axo', 'pid=,ppid=,comm=,args='], {
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
  });
  return output.split(/\r?\n/).flatMap((line) => {
    const match = line.match(/^\s*(\d+)\s+(\d+)\s+(\S+)\s+(.*)$/);
    if (!match) return [];
    return [{
      pid: Number(match[1]),
      parentPid: Number(match[2]),
      name: match[3],
      commandLine: match[4],
    }];
  });
}

function getProcesses() {
  return process.platform === 'win32' ? getWindowsProcesses() : getUnixProcesses();
}

function sameProcess(left, right) {
  return left.pid === right.pid
    && left.name === right.name
    && left.commandLine === right.commandLine;
}

function delay(milliseconds) {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

function signalProcesses(entries, signal) {
  for (const entry of entries) {
    try {
      process.kill(entry.pid, signal);
    } catch (error) {
      if (error.code !== 'ESRCH') {
        throw new Error(`Could not stop ${entry.name} (PID ${entry.pid}): ${error.message}`, {
          cause: error,
        });
      }
    }
  }
}

export async function terminateExistingOmniscienceProcesses() {
  const targets = getOmniscienceProcessTerminationOrder(getProcesses());
  if (targets.length === 0) return 0;

  signalProcesses(targets, 'SIGTERM');
  await delay(400);

  const stillRunning = getProcesses().filter((entry) =>
    targets.some((target) => sameProcess(entry, target)));
  if (stillRunning.length > 0) {
    signalProcesses(stillRunning, 'SIGKILL');
    await delay(100);
  }

  const remaining = getProcesses().filter((entry) =>
    targets.some((target) => sameProcess(entry, target)));
  if (remaining.length > 0) {
    throw new Error(`Could not stop all existing Omniscience processes: ${
      remaining.map(({ name, pid }) => `${name} (PID ${pid})`).join(', ')
    }`);
  }
  return targets.length;
}
