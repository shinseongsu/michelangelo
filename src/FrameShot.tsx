import type { CSSProperties } from 'react';
import type { DesignDoc } from './doc';
import { collectComponents, expand } from './resolve';
import { StaticNode } from './Thumbnail';
import { tokenVariables } from './tokens';

/** A top-level frame of a document drawn small, with that document's components and design values (before/after pictures). */
export function FrameShot({ doc, frameId, width }: { doc: DesignDoc; frameId: string; width: number }) {
  const frame = doc.nodes.find((n) => n.id === frameId);
  if (!frame) return <div className="frame-shot empty">없음</div>;
  const [shown] = expand([frame], collectComponents(doc.nodes));
  const scale = Math.min(1, width / Math.max(1, frame.width));
  const vars = tokenVariables(doc) as CSSProperties;
  return (
    <div className="frame-shot" style={{ width, height: Math.min(frame.height * scale, width * 2.5), ...vars }} aria-hidden="true">
      <div style={{ transform: `scale(${scale})`, transformOrigin: '0 0', width: frame.width, height: frame.height, position: 'relative' }}>
        <StaticNode node={{ ...shown, x: 0, y: 0 }} />
      </div>
    </div>
  );
}
