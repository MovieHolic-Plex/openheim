# Openheim native (Rust + wgpu)

지형, 이동, 채집, 제작, 나무 베기까지 옮긴 버전입니다. 세계 생성은 JS판과 같은 결과를 내며 테스트로 확인합니다.

```sh
cargo run --release                      # 플레이
cargo test                               # 규칙과 세계 생성 검사
cargo run --release -- --shots out       # 창 없이 화면을 PNG 로 저장
cargo run --release -- --bench 10        # 시야 10청크 성능 측정
```

- `core/`: 게임 규칙과 지형. 창이나 GPU를 모릅니다.
- `app/`: 창, 입력, wgpu 렌더러.
- `content/*.json`: 모델과 수치. 게임을 켠 채 저장하면 바로 반영됩니다.
- `content/body.json`: 플레이어의 뼈대, 옷, 등롱 머리. 덩어리(`blobs`)를 고치면 이음새 없는 몸이 다시 만들어집니다.
  이 파일은 내보내기 대상이 아니라 직접 고치는 원본입니다.

동작은 `app/src/character.rs`, 화면은 `app/src/ui.rs`에 있습니다. 글꼴은 Pretendard(SIL OFL)입니다.

나머지 `content` 파일에 대한 주의:
  JS판에서 `node native/tools/export-content.mjs`로 내보낸 파일이라, 다시 내보내면 직접 고친 내용은 덮어써집니다.

그래픽 백엔드는 `WGPU_BACKEND=vulkan|dx12|gl`로 바꿀 수 있습니다.
