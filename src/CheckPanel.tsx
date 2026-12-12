import { useMemo, useState } from 'react';
import type { ComponentProps } from 'react';
import { largeTextItems } from './checks';
import type { CheckKind } from './checks';
import type { DesignDoc } from './doc';
import { Icon } from './Icons';
import { RuleCheck } from './RuleCheck';
import { TextCheckPanel } from './TextCheckPanel';
import type { TextCheckResult } from './TextCheckPanel';
import './textCheck.css';

export type CheckTab = 'text' | CheckKind;

const TABS: { id: CheckTab; label: string }[] = [
  { id: 'text', label: '문구' },
  { id: 'writing', label: '문체' },
  { id: 'design', label: '디자인' },
  { id: 'accessibility', label: '접근성' },
];

type TextProps = Omit<ComponentProps<typeof TextCheckPanel>, 'full' | 'setFull' | 'autoRun'>;

interface Props extends TextProps {
  tab: CheckTab;
  setTab: (tab: CheckTab) => void;
  currentPage: string;
  onReveal: ComponentProps<typeof RuleCheck>['onReveal'];
  onApply: (doc: DesignDoc) => void;
  onUndo: () => void;
  onClose: () => void;
  /** Done once after the first check of the opening tab (scripted screenshots). */
  startAction?: 'reveal' | 'preview' | 'site';
}

/**
 * 점검 panel over the canvas. 문구 measures the rendered canvas under larger fonts and longer copy
 * (textCheck.ts); 문체, 디자인, and 접근성 come from the Rust core with the project's rules file.
 */
export function CheckPanel({ tab, setTab, currentPage, onReveal, onApply, onUndo, onClose, startAction, ...text }: Props) {
  const [full, setFull] = useState<TextCheckResult | null>(null);
  const [autoRun, setAutoRun] = useState(false);
  const largeText = useMemo(() => largeTextItems(full, text.doc), [full, text.doc]);

  const open = (next: CheckTab) => {
    // Only 문구 draws the canvas with stressed copy; the other tabs check the design as it is.
    if (next !== 'text') text.setStress({ fontScale: 1, lengthScale: 1 });
    setAutoRun(false);
    setTab(next);
  };

  return (
    <div className="text-check" role="dialog" aria-label="점검">
      <header>
        <h3>점검</h3>
        <button className="icon-btn" aria-label="점검 닫기" onClick={onClose}>
          <Icon name="close" size={14} />
        </button>
      </header>
      <div className="segmented check-tabs" role="tablist" aria-label="점검 종류">
        {TABS.map((t) => (
          <button key={t.id} role="tab" aria-selected={tab === t.id} className={tab === t.id ? 'active' : ''} onClick={() => open(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      {tab === 'text' ? (
        <TextCheckPanel {...text} full={full} setFull={setFull} autoRun={autoRun} />
      ) : (
        <RuleCheck
          key={tab}
          doc={text.doc}
          kind={tab}
          currentPage={currentPage}
          onReveal={onReveal}
          onApply={onApply}
          onUndo={onUndo}
          startAction={startAction}
          largeText={
            tab === 'accessibility'
              ? {
                  items: largeText,
                  onRun: () => {
                    setTab('text');
                    setAutoRun(true);
                  },
                }
              : undefined
          }
        />
      )}
    </div>
  );
}
