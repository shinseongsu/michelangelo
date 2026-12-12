import { Section } from './fields';
import type { DesignNode } from './doc';
import { clearRule, rulesOff } from './layerLint';
import { RULE_LABEL } from './checks';
import type { Store } from './useDesignDoc';
import { updateNodes } from './doc';

/** Whether people press this layer: a link, a press effect, a pointer cursor, or tap/press interactions. */
export const pressable = (n: DesignNode) =>
  Boolean(n.link || n.press || n.style?.cursor === 'pointer' || n.interactions?.some((i) => i.on === 'tap' || i.on === 'press'));

/**
 * 접근성·점검 for one layer: the name a screen reader says for a link or button with only an icon
 * (`ariaLabel`, exported as `aria-label`), and the check rules this layer turned off, which can be
 * turned back on. Shown only when there is something to set.
 */
export function AccessSection({ raw, store }: { raw: DesignNode; store: Store }) {
  const off = rulesOff(raw);
  const named = pressable(raw) || raw.ariaLabel !== undefined;
  if (!named && !off.length) return null;
  const update = (fn: (n: DesignNode) => DesignNode) => store.commit({ ...store.get(), nodes: updateNodes(store.get().nodes, [raw.id], fn) });
  return (
    <Section title="접근성·점검">
      {named && (
        <label className="access-field">
          <span>접근성 이름</span>
          <input
            key={raw.id}
            aria-label="접근성 이름 (aria-label)"
            placeholder="글자가 없을 때 읽어 줄 이름"
            defaultValue={raw.ariaLabel ?? ''}
            onBlur={(e) => {
              const v = e.target.value.trim();
              if (v === (raw.ariaLabel ?? '')) return;
              update((n) => {
                const { ariaLabel: _old, ...rest } = n;
                return (v ? { ...rest, ariaLabel: v } : rest) as DesignNode;
              });
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur();
            }}
          />
        </label>
      )}
      {off.map((rule) => (
        <div key={rule} className="prop-row access-off">
          <span>{RULE_LABEL[rule] ?? rule} 점검 끔</span>
          <button className="link" onClick={() => store.commit(clearRule(store.get(), raw.id, rule))}>
            다시 켜기
          </button>
        </div>
      ))}
    </Section>
  );
}
