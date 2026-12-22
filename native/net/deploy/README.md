# 서버 운영 / Running a server

친구끼리라면 받은 게임 폴더의 `openheim-server`를 실행하고 주소를 알려 주면 됩니다. TCP 27700 포트가 열려 있어야 합니다.
For friends, run `openheim-server` from the game's folder and share your address. TCP port 27700 has to be reachable.

```sh
openheim-server --name "우리 섬" --players 6 --password-file password.txt
openheim-server --ask example.com        # 몇 명이 있는지 묻기
```

세계는 `world.json`에 저장됩니다(`--world`로 변경). 콘텐츠를 고친 서버에 들어오는 사람은 아무것도 설치할 필요가 없습니다. 서버가 콘텐츠를 보내 줍니다.

## 질서 지키기 / Keeping order

게임에서 Enter를 누르고 명령을 칩니다. 이름 대신 `/list`에 나온 `#번호`도 됩니다.

| 명령 | 누가 | |
| --- | --- | --- |
| `/list`, `/id`, `/mute 이름` | 모두 | 함께 있는 사람, 내 표식, 이 사람 말 안 듣기 |
| `/trust 이름`, `/untrust 이름`, `/who` | 모두 | 내가 지은 것을 고치게 허락, 취소, 가까운 것을 누가 지었는지 보기 |
| `/kick 이름` | 관리자 | 내보내기. 5분 동안 못 들어옵니다 |
| `/ban 이름`, `/unban 이름`, `/bans` | 관리자 | 차단. 방금 나간 사람도 됩니다. 접속 주소는 7일 동안 함께 막힙니다 |

남이 지은 것은 허락 없이 해체하거나 궤짝을 열 수 없고, 6 m 안에는 짓지도 못합니다. 관리자는 무엇이든 고칠 수 있습니다. 친구끼리라 이 규칙이 필요 없으면 서버를 `--building everyone`으로 실행합니다.
Only the builder, those they trust and admins can change a building. Start the server with `--building everyone` to turn that off.

관리자를 정하려면 게임에서 `/id`로 나온 표식을 세계 파일 옆의 `admins.txt`에 한 줄로 적습니다. 명령은 바로, 집을 고칠 권한은 다시 들어오면 적용됩니다. 차단 목록은 같은 폴더의 `bans.json`입니다.
To make someone an admin, put the mark they see with `/id` on a line of `admins.txt`, next to the world file. Commands work at once, building rights after they join again.

관리자인지는 `player.json`에 든 비밀 키로 알아봅니다. 이 파일을 남에게 주지 마세요.
Admins are recognised by the secret key in their `player.json`. Never share that file.

## main을 따라가는 리눅스 서버 / A Linux server that follows main

`main`에 머지되면 CI가 서버를 빌드하고, 서버가 1분마다 새 빌드를 확인해 스스로 바꿉니다. GitHub에는 서버 접속 권한을 주지 않습니다.

- 콘텐츠만 바뀐 머지: 실행 중인 서버가 바로 반영합니다. 끊기지 않습니다.
- 코드가 바뀐 머지: 저장, 백업, 재시작. 플레이어는 몇 초 뒤 자동으로 다시 이어집니다.
- 서버는 `confine.py`(Landlock, 리눅스 6.7 이상) 안에서 돕니다. 자기 포트, 세계 폴더, 자기 파일 말고는 건드리지 못합니다.
- 새 빌드가 응답하지 않으면 이전 버전과 백업으로 되돌립니다.

```sh
mkdir -p ~/openheim ~/.config/systemd/user
cp update.sh confine.py ~/openheim/ && chmod +x ~/openheim/*.sh ~/openheim/*.py
cp openheim.service openheim-update.service openheim-update.timer ~/.config/systemd/user/
loginctl enable-linger                              # 로그아웃해도 계속 실행
systemctl --user daemon-reload
systemctl --user enable openheim openheim-update.timer
~/openheim/update.sh                                # 첫 설치
systemctl --user start openheim-update.timer
journalctl --user -u openheim -u openheim-update -f # 지켜보기
```

## 브라우저로 들어오게 하기 / Letting browsers in

브라우저는 `wss://주소/ws`로 접속합니다. 서버는 같은 포트에서 웹소켓도 받으므로, 인증서가 있는 nginx가 넘겨주기만 하면 됩니다. `X-Real-IP`는 같은 컴퓨터의 프록시가 보낼 때만 믿습니다.

```nginx
location = /ws {
    proxy_pass http://127.0.0.1:27700;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
    proxy_set_header X-Real-IP $remote_addr;
}
```

통신은 암호화되지 않습니다. 다른 곳에서 쓰는 비밀번호를 서버 비밀번호로 쓰지 마세요.
Traffic is not encrypted. Do not reuse a password from elsewhere.
