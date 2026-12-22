# 기여하기 / Contributing

게임의 어떤 부분이든 PR로 바꿀 수 있습니다. 밸런스, 새 생물, 새 바이옴, 엔진까지 모두 환영합니다. AI를 써도 좋습니다.
Anything in the game is fair game for a PR. AI-assisted work is welcome.

## 어디를 고치나 / Where things live

모두 `native/` 아래에 있습니다.

| 하고 싶은 것 | 파일 |
| --- | --- |
| 아이템, 음식, 무기, 제작법 | `content/items.json` |
| 건축 조각의 재료와 규칙 | `content/pieces.json` |
| 생물과 보스의 수치와 공격, 나그네의 말과 거래 | `content/creatures.json` |
| 나무, 바위, 채집물과 출현 확률 | `content/props.json`, `content/spawns.json` |
| 지역마다 삽으로 나오는 것 | `content/digs.json` |
| 모델 | `content/models/`, `content/bodies/` (그림 규칙은 [ART.md](native/ART.md)) |
| 게임 규칙 | `core/src/` (창과 GPU를 모릅니다) |
| 멀티플레이와 서버 | `net/src/` |
| 화면, 메뉴, 소리 | `app/src/` |

`content` 파일은 게임을 켠 채 저장하면 바로 반영됩니다. 잘못된 파일은 이유와 함께 거절되고 이전 상태가 유지됩니다.

## 예: 새 음식 하나

`content/items.json`에 한 줄을 더하고, `content/models/item/mooncapskewer.json`에 모양을 넣으면 끝입니다.

```json
"mooncapskewer": {"name":["버섯 꼬치","Mooncap skewer"],"stack":20,"recipe":{"mooncap":2,"wood":1},"station":"hearth","food":{"hp":24,"stamina":26,"heal":2,"time":600}}
```

## 머지되면 / After a merge

`content`만 고친 PR은 서버에 끊김 없이 반영되고, 코드를 고친 PR은 서버가 몇 초 재시작하며 플레이어는 자동으로 다시 이어집니다.
네트워크 메시지의 모양이 바뀌면 `cargo test`가 `PROTOCOL`을 올리라고 알려 줍니다. 그때는 플레이어가 새 버전을 받아야 하므로 꼭 필요할 때만 바꿉니다.

## 규칙 / Rules

1. **직접 만든 것만.** 다른 게임의 이름, 캐릭터, 모델, 음악, 맵을 옮기거나 살짝 바꿔 넣지 않습니다.
2. 새 의존성은 이슈에서 먼저 이야기합니다.
3. 플레이어가 보는 글은 `[한국어, English]` 쌍으로 씁니다. 한쪽만 할 수 있다면 PR에 적어 주세요.
4. `cargo test --release`가 통과해야 합니다. 빠진 재료와 깨진 모델을 잡아 줍니다.
5. 보이는 것이 바뀌었다면 스크린샷을 붙입니다. `cargo run --release -- --shots out`이 창 없이 찍어 줍니다.

기여한 내용은 MIT 라이선스로 공개됩니다.
