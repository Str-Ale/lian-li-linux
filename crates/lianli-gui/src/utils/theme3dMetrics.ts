export type Theme3dUnit = "Percent" | "Celsius" | "Rpm" | "Watt" | "Volt" | "Ghz" | "Gb" | "Speed";

interface Theme3dMetric {
  unit: Theme3dUnit;
  automatic: boolean;
}

// Mirrors METRICS in lianli-shared/src/theme3d.rs; `automatic` marks the metrics that have a SensorCategory.
export const THEME3D_METRICS: Record<string, Theme3dMetric> = {
  CPULOAD: { unit: "Percent", automatic: true },
  GPULOAD: { unit: "Percent", automatic: true },
  RAMLOAD: { unit: "Percent", automatic: true },
  DRVLOAD: { unit: "Percent", automatic: false },
  CPUTEMP: { unit: "Celsius", automatic: true },
  GPUTEMP: { unit: "Celsius", automatic: true },
  HDDTEMP: { unit: "Celsius", automatic: false },
  CPUFAN: { unit: "Rpm", automatic: false },
  GPUFAN: { unit: "Rpm", automatic: false },
  PUMPLIANLI: { unit: "Rpm", automatic: false },
  CPUPWR: { unit: "Watt", automatic: false },
  GPUPWR: { unit: "Watt", automatic: false },
  CPUVOLTAGE: { unit: "Volt", automatic: false },
  GPUVOLTAGE: { unit: "Volt", automatic: false },
  CPUCLOCK_G: { unit: "Ghz", automatic: false },
  GPUCLOCK_G: { unit: "Ghz", automatic: true },
  RAM_GB: { unit: "Gb", automatic: true },
  UPSPEED: { unit: "Speed", automatic: true },
  DOWNDSPEED: { unit: "Speed", automatic: true },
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
  const unit = THEME3D_METRICS[metric]?.unit;
  return unit ? (BAR_MAX_SUFFIX[unit] ?? null) : null;
}

export function hasAutomaticSensor(metric: string): boolean {
  return THEME3D_METRICS[metric]?.automatic ?? false;
}
