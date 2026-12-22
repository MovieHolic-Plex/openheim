# 기여하기 / Contributing

게임의 어떤 부분이든 PR로 바꿀 수 있습니다. 밸런스, 새 몬스터, 새 바이옴, 엔진 교체까지 모두 환영합니다.
Anything in the game is fair game for a PR.

## 어디를 고치나 / Where things live

| 하고 싶은 것 | 파일 |
| --- | --- |
| 아이템, 음식, 무기, 제작법 | `src/content/items.js` |
| 건축 조각 | `src/content/pieces.js` |
| 몬스터, 보스, 공격 패턴 | `src/content/creatures.js` |
| 나무, 바위, 채집물과 출현 확률 | `src/content/props.js` |
| 안내 목표 | `src/content/goals.js` |
| 섬 모양과 바이옴 | `src/world/terrain.js` |
| 조작감, 전투 | `src/game/player.js`, `src/game/game.js` |
| 화면과 메뉴 | `src/ui/hud.js`, `index.html`, `style.css` |
| 그래픽, 소리 | `src/engine/` |

## 예: 새 음식 하나

`src/content/items.js`에 항목을 더하면 끝입니다. 제작 목록, 툴팁, 바닥에 떨어진 모습까지 자동으로 생깁니다.

```js
skewer: {
  name: ['버섯 꼬치', 'Mooncap skewer'], icon: '🍢', stack: 20,
  recipe: { mooncap: 2, wood: 1 }, station: 'hearth',
  food: { hp: 24, stamina: 26, heal: 2, time: 600 },
  build: () => new Shape().cyl(0.02, 0.02, 0.6, 4, 0xa87c55).ball(0.1, 0x8ea2ff, { at: [0, 0.4, 0] }),
},
```

브라우저 콘솔에서 `openheim.inv.add('skewer', 5)`로 바로 시험할 수 있습니다.

## 규칙 / Rules

1. **직접 만든 것만.** 다른 게임의 이름, 캐릭터, 모델, 음악, 맵을 옮기거나 살짝 바꿔 넣지 않습니다.
2. **의존성과 빌드 단계를 추가하지 않습니다.** 필요하다면 이슈에서 먼저 이야기합니다.
3. 플레이어가 보는 글은 `[한국어, English]` 쌍으로 씁니다. 한쪽만 할 수 있다면 PR에 적어 주세요.
4. `npm test`가 통과해야 합니다. 빠진 재료, 얻을 수 없는 아이템, 깨진 모델을 잡아 줍니다.
5. 보이는 것이 바뀌었다면 스크린샷을 붙입니다.

기여한 내용은 MIT 라이선스로 공개됩니다.
