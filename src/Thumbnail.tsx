import type { CSSProperties } from 'react';
import { collectComponents, expand, makeInstance } from './resolve';
import type { DesignDoc, DesignNode, VariantValues } from './doc';
import { nodeCss } from './render';
import { isMedia } from './media';
import { MediaPlayer } from './MediaPlayer';

/** Draws layers without canvas ids, so pickers and popovers never take part in canvas hit tests. */
export function StaticNode({ node, parent }: { node: DesignNode; parent?: DesignNode }) {
  return (
    <div style={nodeCss(node, parent) as CSSProperties}>
      {node.type === 'text' && node.text}
      {node.type === 'image' && <img src={node.src} alt="" draggable={false} className="fill" />}
      {isMedia(node.type) && <MediaPlayer node={node} still />}
      {node.children?.map((child) => (
        <StaticNode key={child.id} node={child} parent={node} />
      ))}
    </div>
  );
}

/** A component scaled into a `size` box, in the variant `values` pick. */
export function Thumbnail({ doc, componentId, values, size }: { doc: DesignDoc; componentId: string; values?: VariantValues; size: number }) {
  const components = collectComponents(doc.nodes);
  const main = components.get(componentId);
  if (!main) return <div className="thumb" style={{ width: size, height: size }} />;
  const [shown] = expand(
    [
      {
        ...makeInstance(main, 0, 0, values),
        id: `thumb-${main.id}`,
        widthMode: main.widthMode === 'fill' ? 'fixed' : main.widthMode,
        heightMode: main.heightMode === 'fill' ? 'fixed' : main.heightMode,
      },
    ],
    components,
  );
  const scale = Math.min(1, (size - 4) / Math.max(1, main.width), (size - 4) / Math.max(1, main.height));
  return (
    <div className="thumb" style={{ width: size, height: size }} aria-hidden="true">
      <div className="thumb-inner" style={{ transform: `translate(-50%, -50%) scale(${scale})`, width: main.width, height: main.height }}>
        <StaticNode node={{ ...shown, x: 0, y: 0 }} />
      </div>
    </div>
  );
}
