# 서버 운영 / Running a server

친구끼리라면 받은 게임 폴더의 `openheim-server`를 실행하고 주소를 알려 주면 됩니다. TCP 27700 포트가 열려 있어야 합니다.
For friends, run `openheim-server` from the game's folder and share your address. TCP port 27700 has to be reachable.

```sh
openheim-server --name "우리 섬" --players 6 --password-file password.txt
openheim-server --ask example.com        # 몇 명이 있는지 묻기
```

세계는 `world.json`에 저장됩니다(`--world`로 변경). 콘텐츠를 고친 서버에 들어오는 사람은 아무것도 설치할 필요가 없습니다. 서버가 콘텐츠를 보내 줍니다.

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

통신은 암호화되지 않습니다. 다른 곳에서 쓰는 비밀번호를 서버 비밀번호로 쓰지 마세요.
Traffic is not encrypted. Do not reuse a password from elsewhere.
