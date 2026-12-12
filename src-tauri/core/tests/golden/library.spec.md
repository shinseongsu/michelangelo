# Button

Pill button

- 메인 컴포넌트: `button`
- 인스턴스: 4개 (다른 컴포넌트 안을 거쳐 2개)

## 변형

| 변형 id | 값 |
| --- | --- |
| `button` | Size=Small, State=Default |
| `button-large` | Size=Large, State=Default |
| `button-pressed` | Size=Small, State=Pressed |
| `button-disabled` | Size=Small, State=Disabled |
| `button-large-pressed` | Size=Large, State=Pressed |

- Size: Small / Large (기본 Small)
- State: Default / Pressed / Disabled (기본 Default)
- 조합 5개

## 속성

- Label · 글자 · 레이어 Label · 기본값 확인
- Show icon · 보이기 · 레이어 Icon · 기본값 true
- Icon · 바꾸기 · 레이어 Icon · 기본값 icon-arrow

## 크기·레이아웃

- 너비 내용에 맞춤 · 높이 내용에 맞춤
- 레이아웃: row, gap 8, padding 12, align center, justify center

## 디자인 값

- --token-brand (#3355ff) → Button.background
- --token-ink (#111827) → Button.background (button-pressed)
- --token-radius-pill (999px) → Button.borderRadius
- --token-space-3 (12px) → Button.padding

## 직접 쓴 값

- Label.fontSize = 15
- Label.fontWeight = 600
- Label.color = #ffffff
- Label.fontSize = 18 (button-large)
- Button.opacity = 0.4 (button-disabled)

## 상태

- 눌림: 있음 — button-pressed, button-large-pressed (press 효과)
- 비활성: 있음 — button-disabled
- 올림: 없음
- 포커스: 없음
- 선택: 없음
- 불러오는 중: 없음

## 체크리스트

- [고칠 것] 글자 대비: 비활성을 뺀 변형 4개에서 글자 3곳이 기준보다 낮아요 (가장 낮은 대비 2.61:1)
- [확인 필요] 누르는 영역: 짧은 쪽이 40px로 권장 44px보다 작아요
- [통과] 상태: 눌림·비활성 상태가 있어요
- [확인 필요] 토큰 사용: 토큰 사용률 50% · 직접 쓴 값 4곳

## 구성

- Button (frame)
  - Label (text)
  - Icon (instance)

이 문서는 Michelangelo가 디자인 파일에서 만들었어요. 디자인을 바꾸면 다시 만드세요.
