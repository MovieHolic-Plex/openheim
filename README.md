<img src="assets/icon.svg" width="64" height="64" alt="">

# Openheim

**누구나 PR로 무엇이든 바꿀 수 있는 오픈소스 생존 제작 게임.**
An open-source survival-crafting game where anyone can change anything by PR.

### [openheim.online](https://openheim.online)

### [▶ 브라우저에서 바로 하기 / Play in the browser](https://openheim.online/play/) · [내려받기 / Download](https://github.com/MovieHolic-Plex/openheim/releases/tag/latest-build)

Windows, Linux, macOS. 압축을 풀고 `openheim`을 실행하면 됩니다. main에 머지될 때마다 새로 빌드됩니다.
서명이 없어 처음 실행할 때 경고가 나올 수 있습니다. The builds are unsigned, so your system may warn you the first time.

![등대지기의 집](docs/images/house.png)

등대가 모두 꺼진 군도에서 늙은 등대지기가 되어 채집하고, 짓고, 싸우고, 걸어 다니는 거대한 종을 깨웁니다.
세계관, 캐릭터, 아트, 맵, 음악은 모두 이 프로젝트의 오리지널입니다.

| | |
| --- | --- |
| ![숲](docs/images/forest.png) | ![늙은 종지기](docs/images/boss.png) |

## 지금 되는 것 / What works

- 시드로 만들어지는 섬: 해안, 초원, 호박숲, 현무암 고원, 낮과 밤
- 채집, 벌목, 제작, 음식. 쓰러지는 나무는 사람도 집도 부숩니다
- 건축 22종: 스냅, 구조 지지, 문, 궤짝, 침상, 작업대, 화덕, 가마
- 막기, 받아치기, 구르기, 활, 생물 3종과 보스 늙은 종지기, 활공하는 날개천
- 자동 저장, 코드로 합성한 소리와 음악, 한국어와 영어

- 멀티플레이: 최대 10명이 한 세계에서. 채팅과 강퇴, 차단. 내가 지은 집은 내가 허락한 사람만 고칩니다. 서버의 콘텐츠를 자동으로 받으므로 고친 서버에도 바로 들어갑니다

아직 없는 것 / Not yet: 지도, 배, 농사.

## 함께 하기 / Play together

첫 화면에서 이름을 넣고 **공식 서버**(`play.openheim.online`)를 누르거나 다른 서버 주소를 넣습니다. 받은 폴더의 `openheim-server`를 실행하면 누구나 서버를 열 수 있습니다: [서버 운영](native/net/deploy/README.md).
On the first screen, enter a name and pick the **official server**, or type another address. Anyone can host with the `openheim-server` that comes with the game.

## 조작 / Controls

| | |
| --- | --- |
| WASD, Shift, Space, F | 이동, 달리기, 점프(공중에서 누르고 있으면 활공), 구르기 |
| 왼쪽 클릭, 오른쪽 클릭 | 공격, 막기 |
| E, Tab, 1~8 | 상호작용, 가방과 제작, 아이템 선택 |
| Enter | 함께 할 때 대화. `/trust 이름`으로 같이 짓기, `/help`로 명령 보기 |
| 망치를 들었을 때 | Q 목록, 휠 회전, 클릭 놓기, 우클릭 해체, Shift 붙지 않게 |

## 직접 빌드 / Build it yourself

[Rust](https://rustup.rs)가 필요합니다. 리눅스는 `libasound2-dev`와 `pkg-config`도 설치합니다.

```sh
cd native
cargo run --release
cargo test --release
```

브라우저 판은 `native/web/build.sh`로 만듭니다. For the browser version, see `native/web/build.sh`.

## 기여 / Contribute

`native/content`의 JSON만 고쳐도 아이템, 생물, 건축 조각이 바뀌고, 켜 둔 게임에 바로 반영됩니다. [CONTRIBUTING.md](CONTRIBUTING.md)를 보세요.

저장소 맨 위의 `src/`는 이 게임이 시작된 브라우저 시제품입니다. Node.js 20 이상에서 `npm start`로 실행합니다.

[MIT License](LICENSE). 글꼴 Pretendard는 [SIL OFL](native/app/assets/Pretendard-LICENSE.txt)입니다.
