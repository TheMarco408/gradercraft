import type { ComputerDetails } from '@/api/help';

export function formatBytes(bytes: number | null | undefined) {
  if (bytes === null || bytes === undefined) return 'Unknown';
  const units = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return unit === 0
    ? `${value} bytes`
    : `${value.toFixed(value < 10 ? 1 : 0)} ${units[unit]}`;
}

/** Memory as computers label it (powers of 1024): 32 GB, not 34 GB. */
export function formatMemory(bytes: number | null | undefined) {
  if (bytes === null || bytes === undefined) return 'Unknown';
  const gigabytes = bytes / 1024 ** 3;
  return gigabytes >= 1
    ? `${Number(gigabytes.toFixed(gigabytes < 10 ? 1 : 0))} GB`
    : `${Math.round(bytes / 1024 ** 2)} MB`;
}

/** The details a bug report needs, without the computer's name. */
export function bugReportDetails(computer: ComputerDetails) {
  return [
    `GraderCraft ${computer.app_version}`,
    `${computer.os_name} ${computer.os_version} (${computer.architecture})`,
    `Processor: ${computer.processor ?? 'unknown'}, ${computer.cores ?? '?'} cores`,
    `Memory: ${formatMemory(computer.memory_bytes)}`,
    `Free space: ${formatBytes(computer.disk_free_bytes)} of ${formatBytes(computer.disk_total_bytes)}`,
    `Tesseract: ${computer.tesseract_version ?? 'not installed (optional)'}`,
  ].join('\n');
}
