/**
 * axe-core's rule names in Korean for the 내보낸 사이트 점검 results. axe-core's own Korean locale (`locales/ko.json`) is
 * applied too, but it lacks newer rules (target-size, aria-prohibited-attr, …) and its wording is stiff, so the rules a
 * designed site meets most often are written here in the editor's voice; others fall back to ko.json, then to English.
 */
export const RULE_KO: Record<string, string> = {
  'color-contrast': '글자와 배경의 대비가 WCAG AA 기준보다 낮아요',
  'link-name': '링크에 읽을 수 있는 이름이 없어요',
  'button-name': '버튼에 읽을 수 있는 이름이 없어요',
  'image-alt': '이미지에 대체 텍스트(alt)가 없어요',
  'target-size': '누르는 영역이 24×24px보다 작아요',
  'html-has-lang': 'html 요소에 언어(lang)가 없어요',
  'document-title': '페이지 제목(title)이 없어요',
  'frame-title': 'iframe에 제목이 없어요',
  'nested-interactive': '누르는 요소 안에 또 누르는 요소가 있어요',
  'aria-prohibited-attr': '이 요소에 쓸 수 없는 ARIA 속성이 있어요',
  'aria-conditional-attr': '역할과 맞지 않는 ARIA 속성이 있어요',
  'aria-deprecated-role': '더 쓰지 않는 ARIA 역할을 썼어요',
  'aria-braille-equivalent': '점자용 ARIA 속성에 맞는 일반 속성이 없어요',
  'aria-tab-name': '탭에 읽을 수 있는 이름이 없어요',
  'meta-refresh-no-exceptions': '페이지가 저절로 새로 고쳐져요',
  'summary-name': 'summary 요소에 읽을 수 있는 이름이 없어요',
  'duplicate-id-aria': 'ARIA가 가리키는 id가 겹쳐요',
  'video-caption': '동영상에 자막이 없어요',
  'scrollable-region-focusable': '스크롤되는 영역에 키보드로 갈 수 없어요',
  'role-img-alt': '그림 역할 요소에 대체 텍스트가 없어요',
  'svg-img-alt': 'SVG 그림에 대체 텍스트가 없어요',
  'input-image-alt': '이미지 버튼에 대체 텍스트가 없어요',
  label: '입력 칸에 이름표(label)가 없어요',
};

interface Locale {
  rules?: Record<string, { help?: string }>;
}

/** The Korean name of an axe-core rule: ours, else axe-core's Korean locale, else what axe-core said. */
export function ruleHelp(rule: string, help: string, locale?: Locale | null): string {
  return RULE_KO[rule] ?? locale?.rules?.[rule]?.help ?? help;
}
