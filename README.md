<img src="assets/icon.svg" width="64" height="64" alt="">

# Openheim

**누구나 PR로 무엇이든 바꿀 수 있는 오픈소스 생존 제작 게임.**
An open-source survival-crafting game where anyone can change anything by PR.

![등롱 앞의 집](docs/images/house.png)

등대가 모두 꺼진 군도에서 늙은 등대지기가 되어 채집하고, 짓고, 싸우고, 걸어 다니는 거대한 종을 깨웁니다.
장르는 생존 제작이지만 세계관·캐릭터·아트·맵·음악은 모두 이 프로젝트의 오리지널입니다.

## 네이티브판 / Native client (Rust + wgpu)

앞으로의 본편입니다. [Rust](https://rustup.rs)만 있으면 됩니다.

```sh
cd native
cargo run --release     # 플레이
cargo test --release    # 규칙과 콘텐츠 검사
```

- 채집, 벌목, 제작, 음식, 건축(22종, 스냅, 구조 지지, 문, 궤짝, 침상, 작업대)
- 생물 3종과 보스 늙은 종지기: 막기, 받아치기, 구르기, 활, 활공하는 날개천
- 자동 저장(`--new`로 새 세계), 코드로 합성한 효과음과 음악
- `native/content`의 JSON을 고치면 실행 중인 게임에 바로 반영됩니다. 그림 규칙은 [ART.md](native/ART.md)
- 조작: WASD, Shift 달리기, Space 점프, F 구르기, E 상호작용, Tab 가방, 왼쪽 클릭 공격, 오른쪽 클릭 막기. 망치를 들면 Q 목록, 휠 회전, 클릭 놓기, 우클릭 해체
- 아직 없음: 멀티플레이, 지도, 배, 농사

## 브라우저판 실행 / Run the browser prototype

Node.js 20 이상만 있으면 됩니다. 설치할 패키지도, 빌드 단계도 없습니다.

```sh
npm start        # http://localhost:5173
npm test         # 콘텐츠·건축·인벤토리·지형 검사
node tools/drive.mjs tests/playthrough.mjs   # 헤드리스 Chrome 으로 전체 플레이 검증
```

## 지금 되는 것 / What works

- 시드 기반 섬 생성: 해안, 초원, 호박숲, 현무암 고원
- 채집과 벌목: 쓰러지는 나무는 적과 플레이어를 다치게 하고 옆 나무도 넘어뜨립니다
- 스냅 건축과 구조 지지: 받침을 빼면 무너집니다
- 음식 3칸이 최대 체력과 기력을 정하고, 지붕과 불이 있으면 '포근함'을 얻습니다
- 콤보, 막기, 받아치기, 구르기, 활
- 생물 3종과 보스 '늙은 종지기', 보상인 활공 날개천
- 낮과 밤, 지도, 자동 저장, 한국어/영어

아직 없는 것: **멀티플레이**, 배, 농사, 지형 변형, 게임패드.

## 기여 / Contribute

아이템 하나 추가하는 데 10줄이면 됩니다. [CONTRIBUTING.md](CONTRIBUTING.md)를 보세요.

## 엔진 / Engine

`src/engine`은 외부 라이브러리 없이 직접 만든 WebGL2 엔진입니다: 인스턴싱, 그림자, 점광원, 물, 입자, HDR 블룸, 관절 리그, 합성 사운드.
이미지·모델·음원 파일이 없습니다. 모든 모델과 소리가 코드라서 PR에서 그대로 리뷰할 수 있습니다.

[MIT License](LICENSE)
