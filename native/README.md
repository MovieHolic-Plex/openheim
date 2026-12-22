# Openheim native (Rust + wgpu)

```sh
cargo run --release                             # 플레이
cargo run --release -- --new                    # 저장된 세계를 따로 보관하고 새로 시작
cargo run --release -p openheim-net             # 서버 실행
cargo run --release -- --join localhost         # 바로 접속
cargo test --release                            # 규칙, 콘텐츠, 소리 검사
cargo run --release -- --shots out              # 창 없이 화면을 PNG로 저장
cargo run --release -- --model piece/wall a.png # 모델 하나를 여섯 방향에서 보기
cargo run --release -- --bench 7 fight          # 성능 측정
```

- `core/`: 게임 규칙, 지형, 저장. 창이나 GPU를 모릅니다.
- `net/`: 멀티플레이. 서버 `openheim-server`, 접속과 예측, [운영 방법](net/deploy/README.md).
- `app/`: 창, 입력, wgpu 렌더러, 소리.
- `content/`: 수치와 모델. 게임을 켠 채 저장하면 바로 반영됩니다.
- `tools/art/`: 모델 JSON을 만드는 스크립트.

그래픽 백엔드는 `WGPU_BACKEND=vulkan|dx12|gl`로 바꿀 수 있습니다.
