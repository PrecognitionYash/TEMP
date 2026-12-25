import { useEffect, useRef, type MutableRefObject } from 'react';

import type { TelemetryFrame } from '../../api/types';

interface LevelMeterProps {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  isRecording: boolean;
  clipped: boolean;
  elapsedSec: number;
}

const DB_FLOOR = -60;

function dbToUnit(db: number): number {
  if (!Number.isFinite(db) || db <= DB_FLOOR) return 0;
  return Math.min(1, Math.max(0, (db - DB_FLOOR) / -DB_FLOOR));
}

function formatTime(totalSec: number): string {
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

export function LevelMeter({ telemetryRef, isRecording, clipped, elapsedSec }: LevelMeterProps) {
  const peakBarRef = useRef<HTMLDivElement>(null);
  const rmsBarRef = useRef<HTMLDivElement>(null);
  const dbReadoutRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!isRecording) {
      if (peakBarRef.current) peakBarRef.current.style.transform = 'scaleX(0)';
      if (rmsBarRef.current) rmsBarRef.current.style.transform = 'scaleX(0)';
      if (dbReadoutRef.current) dbReadoutRef.current.textContent = 'PK -∞ · RMS -∞ dBFS';
      return;
    }

    // Mutate bar transforms directly in rAF to avoid 20 Hz React reconciliation churn.
    let rafId = 0;
    const render = () => {
      const { peakDbfs, rmsDbfs } = telemetryRef.current;
      if (peakBarRef.current) peakBarRef.current.style.transform = `scaleX(${dbToUnit(peakDbfs)})`;
      if (rmsBarRef.current) rmsBarRef.current.style.transform = `scaleX(${dbToUnit(rmsDbfs)})`;
      if (dbReadoutRef.current) {
        const pk = peakDbfs <= -95 ? '-∞' : peakDbfs.toFixed(1);
        const rms = rmsDbfs <= -95 ? '-∞' : rmsDbfs.toFixed(1);
        dbReadoutRef.current.textContent = `PK ${pk} · RMS ${rms} dBFS`;
      }
      rafId = requestAnimationFrame(render);
    };
    rafId = requestAnimationFrame(render);
    return () => cancelAnimationFrame(rafId);
  }, [isRecording, telemetryRef]);

  return (
    <section className="card" aria-label="Live input level meter">
      <div className="meter-header">
        <span className="section-label">Live Level</span>
        <div className="row">
          <span className="mono" style={{ fontSize: 12 }}>{formatTime(elapsedSec)}</span>
          {clipped && <span className="badge badge-clip">CLIP</span>}
        </div>
      </div>
      <div className="meter-track" role="meter" aria-label="Peak and RMS level">
        <div ref={peakBarRef} className="meter-fill meter-peak" />
        <div ref={rmsBarRef} className="meter-fill meter-rms" />
      </div>
      <span ref={dbReadoutRef} className="mono" style={{ fontSize: 12, color: 'var(--text-muted)' }}>
        PK -∞ · RMS -∞ dBFS
      </span>
    </section>
  );
}
