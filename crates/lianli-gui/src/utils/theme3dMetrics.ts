export type Theme3dUnit = "Percent" | "Celsius" | "Rpm" | "Watt" | "Volt" | "Ghz" | "Gb" | "Speed";

export const THEME3D_METRIC_UNITS: Record<string, Theme3dUnit> = {
  CPULOAD: "Percent",
  GPULOAD: "Percent",
  RAMLOAD: "Percent",
  DRVLOAD: "Percent",
  CPUTEMP: "Celsius",
  GPUTEMP: "Celsius",
  HDDTEMP: "Celsius",
  CPUFAN: "Rpm",
  GPUFAN: "Rpm",
  PUMPLIANLI: "Rpm",
  CPUPWR: "Watt",
  GPUPWR: "Watt",
  CPUVOLTAGE: "Volt",
  GPUVOLTAGE: "Volt",
  CPUCLOCK_G: "Ghz",
  GPUCLOCK_G: "Ghz",
  RAM_GB: "Gb",
  UPSPEED: "Speed",
  DOWNDSPEED: "Speed",
};

const BAR_MAX_SUFFIX: Partial<Record<Theme3dUnit, string>> = {
  Ghz: "GHz",
  Volt: "V",
  Speed: "MB/s",
  Rpm: "RPM",
  Watt: "W",
  Gb: "GB",
};

export function barMaxSuffix(metric: string): string | null {
  const unit = THEME3D_METRIC_UNITS[metric];
  return unit ? (BAR_MAX_SUFFIX[unit] ?? null) : null;
}
